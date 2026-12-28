//! Owned surface syntax. All spans refer to the original UTF-8 snapshot.

mod dump;

use verum_diagnostics::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node<T> {
    pub span: Span,
    pub value: T,
}

pub type Name = Node<String>;
pub type Block = Node<Vec<Stmt>>;
pub type Stmt = Node<Statement>;
pub type Expr = Node<Expression>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub refinements: Vec<Refinement>,
    pub modules: Vec<Module>,
    pub imports: Vec<(String, Name)>,
    pub data: Vec<Data>,
    pub span: Span,
    pub functions: Vec<Node<Function>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refinement {
    pub name: Name,
    pub base: Ty,
    pub predicate: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub name: Name,
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ty {
    pub span: Span,
    pub value: String,
    pub args: Vec<Ty>,
    pub length: Option<usize>,
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if matches!(self.value.as_str(), "+" | "*") && self.args.len() == 2 {
            return write!(f, "({} {} {})", self.args[0], self.value, self.args[1]);
        }
        if let Some(n) = self.length {
            return write!(f, "[{}; {n}]", self.args[0]);
        }
        write!(f, "{}", self.value)?;
        if !self.args.is_empty() {
            write!(
                f,
                "<{}>",
                self.args
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    pub module: String,
    pub name: Name,
    pub generics: Vec<Name>,
    pub is_enum: bool,
    /// One type per struct field. Enum variants carry zero or more types.
    pub members: Vec<(Name, Vec<Ty>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arm {
    pub pattern: Name,
    pub bindings: Vec<Name>,
    pub body: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub asynchronous: bool,
    pub pure: bool,
    pub proof: bool,
    pub decreases: Option<Expr>,
    pub module: String,
    pub generics: Vec<Name>,
    pub name: Name,
    pub params: Vec<Node<Parameter>>,
    pub result: Option<Ty>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: Name,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Specification(Specification),
    Let {
        mutable: bool,
        name: Name,
        ty: Option<Ty>,
        init: Option<Expr>,
    },
    Assign {
        target: Name,
        op: Node<AssignOp>,
        value: Expr,
    },
    Update {
        target: Box<Expr>,
        op: Node<AssignOp>,
        value: Expr,
    },
    Return(Option<Expr>),
    Expr(Expr),
    Block(Block),
    If {
        condition: Expr,
        then_block: Block,
        else_branch: Option<Box<Stmt>>,
    },
    While {
        contract: Option<Box<LoopContract>>,
        condition: Expr,
        body: Block,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Specification {
    Assert(Expr),
    Ghost(Name, Option<Name>, Expr),
    Proof(Name, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopContract {
    pub invariants: Vec<Expr>,
    pub decreases: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    Name(String),
    Applied(String, Vec<Ty>),
    Record {
        name: Name,
        types: Vec<Ty>,
        fields: Vec<(Name, Expr)>,
    },
    Array(Vec<Expr>),
    Field(Box<Expr>, Name),
    Index(Box<Expr>, Box<Expr>),
    Match(Box<Expr>, Vec<Arm>),
    Integer(String),
    Float(String),
    Boolean(bool),
    String(String),
    Group(Box<Expr>),
    Call {
        awaited: bool,
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    Unary {
        op: Node<UnaryOp>,
        operand: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: Node<BinaryOp>,
        right: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Positive,
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}
