pub mod comments;
pub mod doc;
mod printer;

use std::{cell::RefCell, rc::Rc, sync::Arc};

use bumpalo::Bump;
use lasso::Rodeo;

use printer::Printer;

#[derive(Debug, Clone)]
pub struct FormatError {
    errors: Vec<String>,
}

impl FormatError {
    pub fn errors(&self) -> &[String] {
        &self.errors
    }
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} parse error(s)", self.errors.len())
    }
}

impl std::error::Error for FormatError {}

pub fn format_source(source: &str) -> Result<String, FormatError> {
    let rodeo = Rc::new(RefCell::new(Rodeo::default()));
    let bump = Bump::default();
    let content = Arc::new(source.to_string());
    let filename = Rc::new("<memory>".to_string());

    let mut tokens = zeen_lexer::tokenize(&content);
    let mut parser = zeen_parser::Parser::new(
        Rc::clone(&filename),
        Arc::clone(&content),
        &mut tokens,
        &bump,
        Rc::clone(&rodeo),
    );

    let program = match parser.parse_program() {
        Ok(program) => program,
        Err(errors) => {
            return Err(FormatError {
                errors: errors.iter().map(|error| error.to_string()).collect(),
            });
        }
    };

    let interner = rodeo.borrow();

    Ok(Printer::new(source, &interner).format(program))
}
