use disassembler::Register;

/// A set of VM registers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RegisterSet([u64; 4]);

impl RegisterSet {
    pub fn insert(&mut self, register: Register) {
        self.0[usize::from(register) / 64] |= 1 << (register % 64);
    }

    pub fn remove(&mut self, register: Register) {
        self.0[usize::from(register) / 64] &= !(1 << (register % 64));
    }

    pub fn contains(&self, register: Register) -> bool {
        self.0[usize::from(register) / 64] >> (register % 64) & 1 == 1
    }

    pub fn is_empty(&self) -> bool {
        self.0 == [0; 4]
    }

    pub fn len(&self) -> usize {
        self.0.iter().map(|word| word.count_ones() as usize).sum()
    }

    pub fn union(self, other: Self) -> Self {
        self.zip(other, |left, right| left | right)
    }

    pub fn intersection(self, other: Self) -> Self {
        self.zip(other, |left, right| left & right)
    }

    pub fn without(self, other: Self) -> Self {
        self.zip(other, |left, right| left & !right)
    }

    pub fn iter(self) -> impl Iterator<Item = Register> {
        (0..4u8).flat_map(move |index| {
            let mut word = self.0[usize::from(index)];
            std::iter::from_fn(move || {
                let bit = (word != 0).then(|| word.trailing_zeros() as u8)?;
                word &= word - 1;
                Some(index * 64 + bit)
            })
        })
    }

    fn zip(self, other: Self, combine: impl Fn(u64, u64) -> u64) -> Self {
        Self(std::array::from_fn(|index| {
            combine(self.0[index], other.0[index])
        }))
    }
}

impl FromIterator<Register> for RegisterSet {
    fn from_iter<I: IntoIterator<Item = Register>>(registers: I) -> Self {
        let mut set = Self::default();
        for register in registers {
            set.insert(register);
        }
        set
    }
}
