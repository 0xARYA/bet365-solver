//! Finds each value of a build by the shape of the code using it, and settles on one
//! candidate for each.

use analyzer::{Analysis, Constant, Operand, Variable};
use anyhow::{Context, Result, bail, ensure};
use disassembler::{BinaryOp, Instruction, Literal};

/// First round constant of SHA-256, whose table has the same size as the mix table.
const SHA256_FIRST: u32 = 0x428a_2f98;

/// Fields whose value is written into the script.
const STAMP_NAMES: [&str; 3] = ["i_vr", "i_hp", "i_kl"];

pub struct Values {
    pub key: [u8; 16],
    pub prefix: [u8; 4],
    pub filler: Option<[u8; 2]>,
    pub mix_table: [u32; 64],
    pub stamps: [u32; 3],
    pub window_salt: u32,
    /// Where the values above are written, in order, so the shape check can leave them out.
    pub places: Vec<Operand>,
    /// Decoded tables that are not values of the build, to be checked as part of its shape.
    pub fixed_tables: Vec<Vec<u32>>,
}

type Found<T> = Vec<(T, Operand)>;

/// Every candidate for every value, with where it is written.
#[derive(Default)]
struct Candidates {
    table_keys: Found<u32>,
    /// Tables as written, before decoding.
    tables: Found<Vec<i64>>,
    key_words: Vec<(u32, [(u8, Operand); 4])>,
    stamps: [Found<u32>; 3],
    window_salts: Found<u32>,
    versions: Vec<[(u8, Operand); 2]>,
    /// What is passed to `btoa`.
    headers: Vec<Operand>,
    branches: Vec<Branch>,
}

/// `if (index == 0) { variable = 1 }`.
struct Branch {
    index: u32,
    variable: Variable,
    value: u32,
    place: Operand,
}

impl Values {
    pub fn find(analysis: &Analysis) -> Result<Self> {
        let mut candidates = Candidates::default();
        for (index, instruction) in analysis.instructions() {
            candidates.consider(analysis, index, instruction);
        }

        let mut places = Vec::new();
        let (mix_table, fixed_tables) = candidates.tables(&mut places)?;
        let key = candidates.key(&mut places)?;
        let mut stamps = [0; 3];
        for (stamp, (found, name)) in stamps
            .iter_mut()
            .zip(candidates.stamps.iter().zip(STAMP_NAMES))
        {
            *stamp = only(found, name, &mut places)?;
        }
        let window_salt = only(&candidates.window_salts, "window salt", &mut places)?;
        let (prefix, filler) = candidates.prefix(analysis, &mut places)?;
        places.sort_unstable();

        Ok(Self {
            key,
            prefix,
            filler,
            mix_table,
            stamps,
            window_salt,
            places,
            fixed_tables,
        })
    }
}

impl Candidates {
    fn consider(&mut self, analysis: &Analysis, index: usize, instruction: &Instruction) {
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
                    self.tables.extend(list.map(|list| (list, operand(1))));
                }
                2 => self.consider_field(analysis, operand(1), operand(2)),
                _ => {}
            },
            Instruction::Call { arguments, .. } if arguments.len() == 1 => {
                if reads_property(analysis, operand(1), "btoa") {
                    self.headers.push(operand(3));
                }
            }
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
            let number = number(analysis, value);
            self.stamps[stamp].extend(number.map(|number| (number, value)));
        }
    }

    fn key(&self, places: &mut Vec<Operand>) -> Result<[u8; 16]> {
        ensure!(self.key_words.len() == 4, "expected four key words");

        let mut key = [0; 16];
        for (index, word) in &self.key_words {
            let bytes = &mut key[*index as usize * 4..][..4];
            for (byte, (value, place)) in bytes.iter_mut().zip(word) {
                *byte = *value;
                places.push(*place);
            }
        }
        Ok(key)
    }

    /// Decodes every table and tells the mix table from those of the standard algorithms.
    fn tables(&self, places: &mut Vec<Operand>) -> Result<([u32; 64], Vec<Vec<u32>>)> {
        let &[(decoder_key, _), ..] = self.table_keys.as_slice() else {
            bail!("no table decoder found");
        };
        ensure!(
            self.table_keys.iter().all(|(key, _)| *key == decoder_key),
            "conflicting table decoders"
        );
        places.extend(self.table_keys.iter().map(|(_, place)| *place));

        let mut mix_tables = Vec::new();
        let mut fixed_tables = Vec::new();
        for (encoded, place) in &self.tables {
            let decode = |&element: &i64| element as u32 ^ decoder_key;
            let table: Vec<u32> = encoded.iter().map(decode).collect();
            if table.len() == 64 && table[0] != SHA256_FIRST {
                mix_tables.push(table);
            } else {
                fixed_tables.push(table);
            }
            places.push(*place);
        }
        Ok((self.mix_table(&mix_tables, places)?, fixed_tables))
    }

    /// The table is a list in some scripts and a chain of `if (index == 0) ...` in others.
    fn mix_table(&self, lists: &[Vec<u32>], places: &mut Vec<Operand>) -> Result<[u32; 64]> {
        if let [table] = lists {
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
            places.push(branch.place);
        }
        Ok(table)
    }

    /// The header is `btoa(version + marker + filler + ...)`, each two bytes long.
    fn prefix(
        &self,
        analysis: &Analysis,
        places: &mut Vec<Operand>,
    ) -> Result<([u8; 4], Option<[u8; 2]>)> {
        let [header] = self.headers.as_slice() else {
            bail!("expected one btoa call, found {}", self.headers.len());
        };
        let mut terms = Vec::new();
        flatten_sum(analysis, *header, &mut terms);
        let [_, marker, filler, ..] = terms.as_slice() else {
            bail!("unexpected header layout");
        };

        let [[first, second]] = self.versions.as_slice() else {
            bail!("expected one version, found {}", self.versions.len());
        };
        let marker_text = analysis.text(*marker).context("unexpected header marker")?;
        let marker_bytes = two_bytes(marker_text)?;
        places.extend([first.1, second.1, *marker]);

        let prefix = [first.0, second.0, marker_bytes[0], marker_bytes[1]];
        Ok((prefix, header_filler(analysis, *filler, places)?))
    }
}

/// The two bytes written into the script, or `None` when it takes them from the page.
fn header_filler(
    analysis: &Analysis,
    filler: Operand,
    places: &mut Vec<Operand>,
) -> Result<Option<[u8; 2]>> {
    if let Some((index, _)) = analysis.origin(filler)
        && let Some(Constant::Text(text)) = analysis.assigned_constant(index)
    {
        places.push(Operand::new(index, 0));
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
fn table_key(analysis: &Analysis, operand: impl Fn(usize) -> Operand) -> Option<(u32, Operand)> {
    let [_, one] = analysis.sides(operand(1), BinaryOp::Multiply)?;
    let key = number(analysis, operand(2))?;
    (number(analysis, one) == Some(1)).then(|| (key, operand(2)))
}

/// The version is two characters picked from the character table.
fn version(analysis: &Analysis, operand: impl Fn(usize) -> Operand) -> Option<[(u8, Operand); 2]> {
    let index = |slot| {
        let (index, instruction) = analysis.origin(operand(slot))?;
        let key = Operand::new(index, 2);
        matches!(instruction, Instruction::Get { .. }).then(|| byte(analysis, key))?
    };
    Some([index(1)?, index(2)?])
}

/// The bytes of `(a << 24) | (b << 16) | (c << 8) | d`.
fn packed_word(analysis: &Analysis, word: Operand) -> Option<[(u8, Operand); 4]> {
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
fn salt(analysis: &Analysis, value: Operand) -> Option<(u32, Operand)> {
    let [salted, _] = analysis.sides(value, BinaryOp::BitAnd)?;
    let [_, salt] = analysis.sides(salted, BinaryOp::BitXor)?;
    Some((number(analysis, salt)?, salt))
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
    let place = Operand::new(next, 0);
    Some(Branch {
        index: number(analysis, expected)?,
        variable: analysis.variable(place),
        value: whole(*value)?,
        place,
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

fn byte(analysis: &Analysis, operand: Operand) -> Option<(u8, Operand)> {
    let value = u8::try_from(number(analysis, operand)?).ok()?;
    Some((value, operand))
}

/// The elements of `"[1,2,...]"`.
fn number_list(text: &str) -> Option<Vec<i64>> {
    let list = text.strip_prefix('[')?.strip_suffix(']')?;
    list.split(',').map(|item| item.parse().ok()).collect()
}

fn only(found: &Found<u32>, what: &str, places: &mut Vec<Operand>) -> Result<u32> {
    let [(value, place)] = found.as_slice() else {
        bail!("expected one {what}, found {}", found.len());
    };
    places.push(*place);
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
