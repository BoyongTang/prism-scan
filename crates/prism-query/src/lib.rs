//! Compile NDJSON predicates, sieve record spans and evaluate surviving fields.
pub mod ast;
pub mod executor;
pub mod json_eval;
pub mod lexer_parser;
pub mod planner;

pub use ast::Query;
pub use lexer_parser::parse;
