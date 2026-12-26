//! Finds each value of a build by the code that uses it, and settles on one candidate for
//! each.

use analyzer::{Analysis, Constant, Operand, Variable};
use anyhow::{Context, Result, bail, ensure};
use disassembler::{BinaryOp, Instruction, Literal};

use crate::{Build, Script};

/// First round constant of SHA-256, whose table has the same size as the mix table.
const SHA256_FIRST: u32 = 0x428a_2f98;

/// Fields whose value is written into the script.
const STAMP_NAMES: [&str; 3] = ["i_vr", "i_hp", "i_kl"];

/// Every candidate for every value.
#[derive(Default)]
struct Candidates<'p> {
    /// What the script calls itself.
    modes: Vec<&'p str>,
    table_keys: Vec<u32>,
    /// Tables as written, before decoding.
    tables: Vec<Vec<i64>>,
    key_words: Vec<(u32, [u8; 4])>,
    stamps: [Vec<u32>; 3],
    window_salts: Vec<u32>,
    versions: Vec<[u8; 2]>,
    /// What is passed to `btoa`.
    headers: Vec<Operand>,
    branches: Vec<Branch>,
}

/// `if (index == 0) { variable = 1 }`.
struct Branch {
    index: u32,
    variable: Variable,
    value: u32,
}

/// The parts of a header that come before the counter.
struct Header {
    prefix: [u8; 4],
    exempt_version: [u8; 2],
    filler: Option<[u8; 2]>,
}

pub fn find(analysis: &Analysis) -> Result<Build> {
    let mut candidates = Candidates::default();
    for (index, instruction) in analysis.instructions() {
        candidates.consider(analysis, index, instruction);
    }

    let mix_table = candidates.mix_table()?;
    let key = candidates.key()?;

    let mut stamps = [0; 3];
    for (stamp, name) in STAMP_NAMES.into_iter().enumerate() {
        stamps[stamp] = only(&candidates.stamps[stamp], name)?;
    }
    let window_salt = only(&candidates.window_salts, "window salt")?;
    let Header {
        prefix,
        exempt_version,
        filler,
    } = candidates.header(analysis)?;

    Ok(Build {
        script: candidates.script()?,
        key,
        prefix,
        exempt_version,
        filler,
        mix_table,
        stamps,
        window_salt,
    })
}

impl<'p> Candidates<'p> {
    fn consider(&mut self, analysis: &Analysis<'p>, index: usize, instruction: &Instruction) {
        let operand = |slot| Operand::new(index, slot);
        match instruction {
            Instruction::Binary { op, .. } => match op {
                BinaryOp::BitXor => self.table_keys.extend(table_key(analysis, operand)),
                BinaryOp::Add => self.versions.extend(version(analysis, operand)),
                _ => {}
            },
            Instruction::Set { .. } => {
                let slot = number(analysis, operand(1)).filter(|slot| *slot < 4);
                let word = slot.and_then(|slot| Some((slot, packed_word(analysis, operand(2))?)));
                self.key_words.extend(word);
            }
            Instruction::CallVm { arguments, .. } => match arguments.len() {
                1 => {
                    let list = analysis.text(operand(1)).and_then(number_list);
                    self.tables.extend(list);
                }
                2 => self.consider_field(analysis, operand(1), operand(2)),
                _ => {}
            },
            Instruction::Call { arguments, .. } if arguments.len() == 1 => {
                if reads_property(analysis, operand(1), "btoa") {
                    self.headers.push(operand(3));
                }
            }
            Instruction::Load { .. } => self.modes.extend(mode(analysis, index)),
            Instruction::Branch { when: false, .. } => {
                self.branches
                    .extend(branch(analysis, operand(0), index + 1));
            }
            _ => {}
        }
    }

    fn consider_field(&mut self, analysis: &Analysis, name: Operand, value: Operand) {
        let Some(name) = analysis.text(name) else {
            return;
        };
        if name == "i_ws" {
            self.window_salts.extend(salt(analysis, value));
        }
        if let Some(stamp) = STAMP_NAMES.iter().position(|known| *known == name) {
            self.stamps[stamp].extend(number(analysis, value));
        }
    }

    fn script(&self) -> Result<Script> {
        let [mode, others @ ..] = self.modes.as_slice() else {
            bail!("the script does not name itself");
        };
        ensure!(
            others.iter().all(|other| other == mode),
            "the script names itself in several ways"
        );
        Ok(match *mode {
            "g" => Script::Casino,
            "u" => Script::Members,
            "s" => Script::Sportsbook,
            unknown => bail!("unknown script {unknown:?}"),
        })
    }

    fn key(&self) -> Result<[u8; 16]> {
        ensure!(self.key_words.len() == 4, "expected four key words");

        let mut key = [0; 16];
        for (index, word) in &self.key_words {
            key[*index as usize * 4..][..4].copy_from_slice(word);
        }
        Ok(key)
    }

    /// The table is a list in some scripts and a chain of `if (index == 0) ...` in others.
    fn mix_table(&self) -> Result<[u32; 64]> {
        let lists = self.mix_table_lists()?;
        if let [table] = lists.as_slice() {
            return Ok(table.as_slice().try_into()?);
        }
        ensure!(lists.is_empty(), "found {} mix tables", lists.len());

        let mut chains = self
            .branches
            .chunk_by(|one, next| one.variable == next.variable)
            .filter(|chain| chain.len() == 64);
        let (Some(chain), None) = (chains.next(), chains.next()) else {
            bail!("no mix table found");
        };

        let mut table = [0; 64];
        for (position, branch) in chain.iter().enumerate() {
            ensure!(
                branch.index as usize == position,
                "mix table is out of order"
            );
            table[position] = branch.value;
        }
        Ok(table)
    }

    /// The decoded tables that are not those of the standard algorithms.
    fn mix_table_lists(&self) -> Result<Vec<Vec<u32>>> {
        let &[decoder_key, ..] = self.table_keys.as_slice() else {
            bail!("no table decoder found");
        };
        ensure!(
            self.table_keys.iter().all(|key| *key == decoder_key),
            "conflicting table decoders"
        );

        let decode = |&element: &i64| element as u32 ^ decoder_key;
        let tables = self.tables.iter().map(|table| table.iter().map(decode));
        let tables = tables.map(Iterator::collect::<Vec<u32>>);
        Ok(tables
            .filter(|table| table.len() == 64 && table[0] != SHA256_FIRST)
            .collect())
    }

    /// The header is `btoa(version + marker + filler + ...)`, each two bytes long.
    fn header(&self, analysis: &Analysis) -> Result<Header> {
        let [header] = self.headers.as_slice() else {
            bail!("expected one btoa call, found {}", self.headers.len());
        };
        let [[first, second]] = self.versions.as_slice() else {
            bail!("expected one version, found {}", self.versions.len());
        };

        let mut terms = Vec::new();
        flatten_sum(analysis, *header, &mut terms);
        let [version, marker, filler, ..] = terms.as_slice() else {
            bail!("unexpected header layout");
        };
        let marker_text = analysis.text(*marker).context("unexpected header marker")?;
        let marker = two_bytes(marker_text)?;

        let prefix = [*first, *second, marker[0], marker[1]];
        Ok(Header {
            prefix,
            exempt_version: exempt_version(analysis, *version)?,
            filler: header_filler(analysis, *filler)?,
        })
    }
}

/// The text that `if (exempt == 1)` puts in place of the version.
fn exempt_version(analysis: &Analysis, version: Operand) -> Result<[u8; 2]> {
    let variable = analysis.variable(version);
    let mut texts = analysis.instructions().filter_map(|(index, instruction)| {
        let is_replaced = matches!(instruction, Instruction::Load { .. })
            && analysis.variable(Operand::new(index, 0)) == variable;
        match analysis.assigned_constant(index)? {
            Constant::Text(text) if is_replaced => Some(text),
            _ => None,
        }
    });
    let (Some(text), None) = (texts.next(), texts.next()) else {
        bail!("expected one version for exempt pages");
    };
    two_bytes(text)
}

/// The two bytes written into the script, or `None` when it takes them from the page.
fn header_filler(analysis: &Analysis, filler: Operand) -> Result<Option<[u8; 2]>> {
    if let Some((index, _)) = analysis.origin(filler)
        && let Some(Constant::Text(text)) = analysis.assigned_constant(index)
    {
        return two_bytes(text).map(Some);
    }

    let variable = analysis.variable(filler);
    let from_page = analysis.instructions().any(|(index, instruction)| {
        let operand = |slot| Operand::new(index, slot);
        matches!(instruction, Instruction::Call { arguments, .. } if arguments.len() == 1)
            && analysis.variable(operand(0)) == variable
            && reads_property(analysis, operand(1), "atob")
            && reads_property(analysis, operand(3), "SST")
    });
    ensure!(from_page, "unexpected header filler");
    Ok(None)
}

/// The table decoder is `(text * 1) ^ key`.
fn table_key(analysis: &Analysis, operand: impl Fn(usize) -> Operand) -> Option<u32> {
    let [_, one] = analysis.sides(operand(1), BinaryOp::Multiply)?;
    let key = number(analysis, operand(2))?;
    (number(analysis, one) == Some(1)).then_some(key)
}

/// What the script calls itself, from `name || "?"`. `index` is where `"?"` is loaded.
fn mode<'p>(analysis: &Analysis<'p>, index: usize) -> Option<&'p str> {
    let named = index.checked_sub(2)?;
    let falls_back = analysis.assigned_constant(index) == Some(Constant::Text("?"))
        && matches!(
            analysis.instruction(index - 1),
            Instruction::Branch { when: true, .. }
        )
        && matches!(analysis.instruction(named), Instruction::Move { .. })
        && analysis.variable(Operand::new(named, 0)) == analysis.variable(Operand::new(index, 0));
    if !falls_back {
        return None;
    }

    let (name, _) = analysis.origin(Operand::new(named, 1))?;
    match analysis.assigned_constant(name)? {
        Constant::Text(name) => Some(name),
        _ => None,
    }
}

/// The version is two characters picked from the character table.
fn version(analysis: &Analysis, operand: impl Fn(usize) -> Operand) -> Option<[u8; 2]> {
    let index = |slot| {
        let (index, instruction) = analysis.origin(operand(slot))?;
        let key = Operand::new(index, 2);
        matches!(instruction, Instruction::Get { .. }).then(|| byte(analysis, key))?
    };
    Some([index(1)?, index(2)?])
}

/// The bytes of `(a << 24) | (b << 16) | (c << 8) | d`.
fn packed_word(analysis: &Analysis, word: Operand) -> Option<[u8; 4]> {
    let shifted = |operand, by| {
        let [value, amount] = analysis.sides(operand, BinaryOp::ShiftLeft)?;
        (number(analysis, amount) == Some(by)).then(|| byte(analysis, value))?
    };

    let [rest, last] = analysis.sides(word, BinaryOp::BitOr)?;
    let [rest, third] = analysis.sides(rest, BinaryOp::BitOr)?;
    let [first, second] = analysis.sides(rest, BinaryOp::BitOr)?;
    Some([
        shifted(first, 24)?,
        shifted(second, 16)?,
        shifted(third, 8)?,
        byte(analysis, last)?,
    ])
}

/// The constant in `(value ^ constant) & 255`.
fn salt(analysis: &Analysis, value: Operand) -> Option<u32> {
    let [salted, _] = analysis.sides(value, BinaryOp::BitAnd)?;
    let [_, salt] = analysis.sides(salted, BinaryOp::BitXor)?;
    number(analysis, salt)
}

fn branch(analysis: &Analysis, condition: Operand, next: usize) -> Option<Branch> {
    let [_, expected] = analysis.sides(condition, BinaryOp::Equal)?;
    let Instruction::Load {
        value: Literal::Number(value),
        ..
    } = analysis.instruction(next)
    else {
        return None;
    };

    Some(Branch {
        index: number(analysis, expected)?,
        variable: analysis.variable(Operand::new(next, 0)),
        value: whole(*value)?,
    })
}

/// Whether an operand is `....name`.
fn reads_property(analysis: &Analysis, operand: Operand, name: &str) -> bool {
    let Some((index, Instruction::Get { .. })) = analysis.origin(operand) else {
        return false;
    };
    let key = Operand::new(index, 2);
    analysis.text(key) == Some(name)
}

fn flatten_sum(analysis: &Analysis, operand: Operand, terms: &mut Vec<Operand>) {
    match analysis.sides(operand, BinaryOp::Add) {
        Some(sides) => sides
            .into_iter()
            .for_each(|side| flatten_sum(analysis, side, terms)),
        None => terms.push(operand),
    }
}

fn byte(analysis: &Analysis, operand: Operand) -> Option<u8> {
    u8::try_from(number(analysis, operand)?).ok()
}

/// The elements of `"[1,2,...]"`.
fn number_list(text: &str) -> Option<Vec<i64>> {
    let list = text.strip_prefix('[')?.strip_suffix(']')?;
    list.split(',').map(|item| item.parse().ok()).collect()
}

fn only(found: &[u32], what: &str) -> Result<u32> {
    let [value] = found else {
        bail!("expected one {what}, found {}", found.len());
    };
    Ok(*value)
}

fn two_bytes(text: &str) -> Result<[u8; 2]> {
    let mut bytes = text.chars().map(u8::try_from);
    match (bytes.next(), bytes.next(), bytes.next()) {
        (Some(Ok(first)), Some(Ok(second)), None) => Ok([first, second]),
        _ => bail!("header part is not two bytes"),
    }
}

fn number(analysis: &Analysis, operand: Operand) -> Option<u32> {
    match analysis.constant(operand)? {
        Constant::Number(number) => whole(number),
        _ => None,
    }
}

/// As the script's 32-bit arithmetic sees it.
fn whole(number: f64) -> Option<u32> {
    let in_range = (f64::from(i32::MIN)..=f64::from(u32::MAX)).contains(&number);
    (number.fract() == 0.0 && in_range).then_some(number as i64 as u32)
}
