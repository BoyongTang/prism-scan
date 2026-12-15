#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Key(String),
    Index(usize),
}

impl From<&str> for Segment {
    fn from(key: &str) -> Self {
        Self::Key(key.to_owned())
    }
}

pub type FieldPath = Vec<Segment>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    I64(i64),
    U64(u64),
    F64(f64),
}

impl Number {
    /// Both callers first check JSON number syntax. Keep exact integers and
    /// preserve the sign of zero like serde_json's floating representation.
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        if token == "-0" {
            return Some(Self::F64(-0.0));
        }
        if let Ok(i) = token.parse::<i64>() {
            return Some(Self::I64(i));
        }
        if let Ok(u) = token.parse::<u64>() {
            return Some(Self::U64(u));
        }
        token
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .map(Self::F64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    String(String),
    Number(Number),
    Bool(bool),
    Null,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
}

impl Op {
    pub(crate) fn accepts(self, order: std::cmp::Ordering) -> bool {
        match self {
            Self::Eq => order.is_eq(),
            Self::Ne => !order.is_eq(),
            Self::Lt => order.is_lt(),
            Self::Le => order.is_le(),
            Self::Gt => order.is_gt(),
            Self::Ge => order.is_ge(),
            Self::Contains => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Predicate {
    Exists(FieldPath),
    Raw(String),
    Compare(FieldPath, Op, Literal),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Pred(Predicate),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AggSpec {
    Count,
    Stats(FieldPath),
    Project(Vec<FieldPath>),
    GroupCount(FieldPath),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub filter: Option<Expr>,
    pub agg: Option<AggSpec>,
}
