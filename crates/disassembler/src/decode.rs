use anyhow::{Context, Result, ensure};
use extractor::{Machine, Op};
use smallvec::SmallVec;

use crate::instruction::{Address, Binding, Instruction, Literal, RegisterList};

/// The interpreter stops a region by moving the instruction pointer past any bytecode.
const END_OF_REGION: i32 = i32::MAX;

pub fn decode(machine: &Machine) -> Result<Vec<(Address, Instruction)>> {
    let mut reader = Reader {
        machine,
        position: 0,
    };
    let mut instructions = Vec::new();

    while reader.position < machine.bytecode.len() {
        let address = reader.position;
        let instruction = reader
            .instruction()
            .with_context(|| format!("at {address:#x}"))?;
        instructions.push((address as Address, instruction));
    }

    Ok(instructions)
}

struct Reader<'b> {
    machine: &'b Machine,
    position: usize,
}

impl Reader<'_> {
    fn instruction(&mut self) -> Result<Instruction> {
        let opcode = self.byte()?;
        let op = self
            .machine
            .opcodes
            .get(&opcode)
            .with_context(|| format!("opcode {opcode}"))?;

        Ok(match *op {
            Op::String => Instruction::Load {
                into: self.byte()?,
                value: self.string()?,
            },
            Op::Byte => Instruction::Load {
                into: self.byte()?,
                value: self.byte()?.into(),
            },
            Op::Double => {
                let (into, bytes) = (self.byte()?, self.bytes()?);
                Instruction::Load {
                    into,
                    value: f64::from_be_bytes(bytes).into(),
                }
            }
            Op::Int32 => self.load_int32()?,
            Op::Array => Instruction::Array {
                into: self.byte()?,
                items: self.registers()?,
            },
            Op::Move => Instruction::Move {
                into: self.byte()?,
                from: self.byte()?,
            },
            Op::Eval => Instruction::Eval {
                into: self.byte()?,
                code: self.byte()?,
            },
            Op::Get => Instruction::Get {
                into: self.byte()?,
                object: self.byte()?,
                key: self.byte()?,
            },
            Op::Set => Instruction::Set {
                object: self.byte()?,
                key: self.byte()?,
                value: self.byte()?,
            },
            Op::Binary(op) => Instruction::Binary {
                op,
                into: self.byte()?,
                left: self.byte()?,
                right: self.byte()?,
            },
            Op::Call => Instruction::Call {
                into: self.byte()?,
                function: self.byte()?,
                this: self.byte()?,
                arguments: self.registers()?,
            },
            Op::New => Instruction::New {
                into: self.byte()?,
                constructor: self.byte()?,
                arguments: self.registers()?,
            },
            Op::Closure => Instruction::Closure {
                into: self.byte()?,
                entry: self.address()?,
                parameters: self.registers()?,
            },
            Op::CallVm => {
                let (entry, into) = (self.address()?, self.byte()?);
                Instruction::CallVm {
                    into,
                    entry,
                    arguments: self.bindings()?,
                }
            }
            Op::Return => Instruction::Return {
                value: self.byte()?,
                shared: self.registers()?,
            },
            Op::Jump => Instruction::Jump {
                target: self.address()?,
            },
            Op::JumpIfTrue => self.branch(true)?,
            Op::JumpIfFalse => self.branch(false)?,
            Op::Throw => Instruction::Throw {
                value: self.byte()?,
            },
            Op::Exit => Instruction::Exit,
            Op::Try => Instruction::Try {
                error: self.byte()?,
                catch: self.address()?,
                finally: self.address()?,
                resume: self.address()?,
            },
        })
    }

    fn load_int32(&mut self) -> Result<Instruction> {
        let (into, value) = (self.byte()?, self.int32()?);
        if into != self.machine.registers.ip {
            return Ok(Instruction::Load {
                into,
                value: f64::from(value).into(),
            });
        }

        ensure!(value == END_OF_REGION, "instruction pointer set to {value}");
        Ok(Instruction::EndRegion)
    }

    fn branch(&mut self, when: bool) -> Result<Instruction> {
        Ok(Instruction::Branch {
            condition: self.byte()?,
            when,
            target: self.address()?,
        })
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into()?)
    }

    fn take(&mut self, count: usize) -> Result<&[u8]> {
        let end = self.position + count;
        let bytes = self.machine.bytecode.get(self.position..end);
        self.position = end;
        bytes.context("truncated")
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.bytes::<1>()?[0])
    }

    fn int32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.bytes()?))
    }

    fn address(&mut self) -> Result<Address> {
        Address::try_from(self.int32()?).context("negative address")
    }

    fn string(&mut self) -> Result<Literal> {
        let length = usize::from(u16::from_be_bytes(self.bytes()?));
        let key = self.machine.string_key;

        let characters = self.take(length)?.iter().map(|byte| char::from(byte ^ key));
        let mut text = String::with_capacity(length);
        text.extend(characters);
        Ok(Literal::String(text))
    }

    fn registers(&mut self) -> Result<RegisterList> {
        let count = usize::from(self.byte()?);
        Ok(self.take(count)?.into())
    }

    fn bindings(&mut self) -> Result<SmallVec<[Binding; 8]>> {
        let pairs = self.registers()?;
        ensure!(pairs.len() % 2 == 0, "unpaired call argument");

        Ok(pairs
            .chunks(2)
            .map(|pair| Binding {
                parameter: pair[0],
                argument: pair[1],
            })
            .collect())
    }
}
