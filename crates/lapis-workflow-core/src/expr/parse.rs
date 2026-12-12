use serde_json::Value;

use super::lex::{Token, lex};
use super::{ErrorKind, ExprError, MAX_SOURCE_BYTES};

const MAX_DEPTH: usize = 48;
const ROOTS: [&str; 4] = ["event", "vault", "run", "steps"];
const FUNCTIONS: [(&str, usize); 4] = [
    ("exists", 1),
    ("contains", 2),
    ("startsWith", 2),
    ("endsWith", 2),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Segment {
    Key(String),
    Index(Node),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Node {
    Literal(Value),
    Path(String, Vec<Segment>),
    List(Vec<Node>),
    Not(Box<Node>),
    Binary(Op, Box<Node>, Box<Node>),
    Call(String, Vec<Node>),
}

fn syntax(message: impl Into<String>) -> ExprError {
    ExprError::new(ErrorKind::Syntax, message)
}

pub(super) fn parse(source: &str) -> Result<Node, ExprError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(syntax(format!(
            "expression exceeds {MAX_SOURCE_BYTES} bytes"
        )));
    }
    let mut parser = Parser {
        tokens: lex(source)?,
        at: 0,
        depth: 0,
    };
    let node = parser.or()?;
    match parser.peek() {
        None => Ok(node),
        Some(token) => Err(syntax(format!("unexpected {}", describe(token)))),
    }
}

fn describe(token: &Token) -> String {
    match token {
        Token::Ident(name) => format!("`{name}`"),
        Token::Str(_) => "string".into(),
        Token::Num(_) => "number".into(),
        Token::Punct(p) => format!("`{p}`"),
    }
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn eat(&mut self, punct: &str) -> bool {
        if matches!(self.peek(), Some(Token::Punct(p)) if *p == punct) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, punct: &str) -> Result<(), ExprError> {
        if self.eat(punct) {
            Ok(())
        } else {
            Err(syntax(format!("expected `{punct}`")))
        }
    }

    fn enter(&mut self) -> Result<(), ExprError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(syntax("expression is nested too deeply"));
        }
        Ok(())
    }

    fn or(&mut self) -> Result<Node, ExprError> {
        self.enter()?;
        let mut left = self.and()?;
        while self.eat("||") {
            left = Node::Binary(Op::Or, Box::new(left), Box::new(self.and()?));
        }
        self.depth -= 1;
        Ok(left)
    }

    fn and(&mut self) -> Result<Node, ExprError> {
        let mut left = self.compare()?;
        while self.eat("&&") {
            left = Node::Binary(Op::And, Box::new(left), Box::new(self.compare()?));
        }
        Ok(left)
    }

    fn compare(&mut self) -> Result<Node, ExprError> {
        let left = self.unary()?;
        let op = match self.peek() {
            Some(Token::Punct("==")) => Op::Eq,
            Some(Token::Punct("!=")) => Op::Ne,
            Some(Token::Punct("<")) => Op::Lt,
            Some(Token::Punct("<=")) => Op::Le,
            Some(Token::Punct(">")) => Op::Gt,
            Some(Token::Punct(">=")) => Op::Ge,
            Some(Token::Ident(word)) if word == "in" => Op::In,
            _ => return Ok(left),
        };
        self.at += 1;
        Ok(Node::Binary(op, Box::new(left), Box::new(self.unary()?)))
    }

    fn unary(&mut self) -> Result<Node, ExprError> {
        if self.eat("!") {
            self.enter()?;
            let inner = self.unary()?;
            self.depth -= 1;
            return Ok(Node::Not(Box::new(inner)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Node, ExprError> {
        let mut node = self.primary()?;
        loop {
            if self.eat("[") {
                let index = self.or()?;
                self.expect("]")?;
                node = push_segment(node, Segment::Index(index))?;
                continue;
            }
            if !self.eat(".") {
                break;
            }
            let Some(Token::Ident(name)) = self.next() else {
                return Err(syntax("expected a name after `.`"));
            };
            if matches!(self.peek(), Some(Token::Punct("("))) {
                let mut args = vec![node];
                args.extend(self.arguments()?);
                node = call(name, args, true)?;
            } else {
                node = push_segment(node, Segment::Key(name))?;
            }
        }
        Ok(node)
    }

    fn arguments(&mut self) -> Result<Vec<Node>, ExprError> {
        self.expect("(")?;
        let mut args = Vec::new();
        if !self.eat(")") {
            loop {
                args.push(self.or()?);
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok(args)
    }

    fn primary(&mut self) -> Result<Node, ExprError> {
        match self.next() {
            Some(Token::Str(text)) => Ok(Node::Literal(Value::String(text))),
            Some(Token::Num(number)) => Ok(Node::Literal(number_value(number)?)),
            Some(Token::Punct("-")) => match self.next() {
                Some(Token::Num(number)) => Ok(Node::Literal(number_value(-number)?)),
                _ => Err(syntax("expected a number after `-`")),
            },
            Some(Token::Punct("(")) => {
                let inner = self.or()?;
                self.expect(")")?;
                Ok(inner)
            }
            Some(Token::Punct("[")) => self.list(),
            Some(Token::Ident(name)) => self.named(name),
            Some(token) => Err(syntax(format!("unexpected {}", describe(&token)))),
            None => Err(syntax("expression ended early")),
        }
    }

    fn list(&mut self) -> Result<Node, ExprError> {
        let mut items = Vec::new();
        if !self.eat("]") {
            loop {
                items.push(self.or()?);
                if self.eat("]") {
                    break;
                }
                self.expect(",")?;
            }
        }
        Ok(Node::List(items))
    }

    fn named(&mut self, name: String) -> Result<Node, ExprError> {
        match name.as_str() {
            "true" => return Ok(Node::Literal(Value::Bool(true))),
            "false" => return Ok(Node::Literal(Value::Bool(false))),
            "null" => return Ok(Node::Literal(Value::Null)),
            _ => {}
        }
        if matches!(self.peek(), Some(Token::Punct("("))) {
            let args = self.arguments()?;
            return call(name, args, false);
        }
        if !ROOTS.contains(&name.as_str()) {
            return Err(syntax(format!("unknown identifier `{name}`")));
        }
        Ok(Node::Path(name, Vec::new()))
    }
}

fn number_value(number: f64) -> Result<Value, ExprError> {
    serde_json::Number::from_f64(number)
        .map(Value::Number)
        .ok_or_else(|| syntax("number is out of range"))
}

fn push_segment(node: Node, segment: Segment) -> Result<Node, ExprError> {
    match node {
        Node::Path(root, mut segments) => {
            segments.push(segment);
            Ok(Node::Path(root, segments))
        }
        _ => Err(syntax(
            "only `event`, `vault` and `run` paths can be indexed",
        )),
    }
}

fn call(name: String, args: Vec<Node>, method: bool) -> Result<Node, ExprError> {
    let Some((_, arity)) = FUNCTIONS.iter().find(|(known, _)| *known == name) else {
        return Err(syntax(format!("unknown function `{name}`")));
    };
    if method && name == "exists" {
        return Err(syntax("`exists` is called as `exists(path)`"));
    }
    if args.len() != *arity {
        return Err(syntax(format!("`{name}` takes {arity} argument(s)")));
    }
    Ok(Node::Call(name, args))
}
