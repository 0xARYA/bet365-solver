use crate::variables::Variable;

/// Joins variables found to be the same.
#[derive(Default)]
pub struct Links(Vec<Variable>);

impl Links {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn add(&mut self) -> Variable {
        let variable = self.0.len() as Variable;
        self.0.push(variable);
        variable
    }

    pub fn add_many(&mut self, count: usize) -> Variable {
        let first = self.0.len() as Variable;
        self.0.extend(first..first + count as Variable);
        first
    }

    pub fn root(&mut self, mut variable: Variable) -> Variable {
        while self.0[variable as usize] != variable {
            let above = self.0[variable as usize];
            self.0[variable as usize] = self.0[above as usize];
            variable = above;
        }
        variable
    }

    pub fn join(&mut self, left: Variable, right: Variable) {
        let (left, right) = (self.root(left), self.root(right));
        self.0[left.max(right) as usize] = left.min(right);
    }
}
