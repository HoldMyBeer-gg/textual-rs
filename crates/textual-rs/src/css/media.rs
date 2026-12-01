//! `@media` queries: terminal-size breakpoints for TCSS.
//!
//! Supported syntax (conditions joined with `and`):
//!
//! ```css
//! @media (width < 70) { ... }
//! @media (width >= 70) and (height < 20) { ... }
//! @media (min-width: 70) and (max-width: 119) { ... }
//! ```
//!
//! Sizes are in terminal cells. A rule inside `@media` only takes part in the
//! cascade while its query matches, so a resize re-styles the tree on the next
//! render pass.

use cssparser::{ParseError, Parser, Token};

/// Which terminal dimension a condition tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFeature {
    /// Terminal width in columns.
    Width,
    /// Terminal height in rows.
    Height,
}

/// Comparison operator for a media condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaOp {
    /// `<`
    Lt,
    /// `<=` (also `max-*:`)
    Le,
    /// `>`
    Gt,
    /// `>=` (also `min-*:`)
    Ge,
    /// `=`
    Eq,
}

/// One parenthesised condition, e.g. `(width < 70)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaCondition {
    /// The dimension being tested.
    pub feature: MediaFeature,
    /// The comparison.
    pub op: MediaOp,
    /// The threshold, in cells.
    pub value: u16,
}

impl MediaCondition {
    /// True if this condition holds for a terminal of `width` x `height` cells.
    pub fn matches(&self, width: u16, height: u16) -> bool {
        let actual = match self.feature {
            MediaFeature::Width => width,
            MediaFeature::Height => height,
        };
        match self.op {
            MediaOp::Lt => actual < self.value,
            MediaOp::Le => actual <= self.value,
            MediaOp::Gt => actual > self.value,
            MediaOp::Ge => actual >= self.value,
            MediaOp::Eq => actual == self.value,
        }
    }
}

/// A media query: every condition must match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaQuery {
    /// Conditions joined with `and`.
    pub conditions: Vec<MediaCondition>,
}

impl MediaQuery {
    /// True if all conditions hold for a terminal of `width` x `height` cells.
    pub fn matches(&self, width: u16, height: u16) -> bool {
        self.conditions.iter().all(|c| c.matches(width, height))
    }

    /// Parse a media query prelude such as `(width < 70) and (height >= 20)`.
    pub fn parse<'i>(input: &mut Parser<'i, '_>) -> Result<Self, ParseError<'i, ()>> {
        let mut conditions = Vec::new();
        loop {
            input.expect_parenthesis_block()?;
            let cond = input.parse_nested_block(parse_condition)?;
            conditions.push(cond);
            if input.is_exhausted() {
                break;
            }
            input.expect_ident_matching("and")?;
        }
        Ok(MediaQuery { conditions })
    }
}

fn parse_feature<'i>(
    name: &str,
    input: &Parser<'i, '_>,
) -> Result<MediaFeature, ParseError<'i, ()>> {
    match name {
        "width" => Ok(MediaFeature::Width),
        "height" => Ok(MediaFeature::Height),
        _ => Err(input.new_custom_error(())),
    }
}

fn parse_value<'i>(input: &mut Parser<'i, '_>) -> Result<u16, ParseError<'i, ()>> {
    let loc = input.current_source_location();
    match input.next()? {
        Token::Number {
            int_value: Some(v), ..
        } if (0..=u16::MAX as i32).contains(v) => Ok(*v as u16),
        t => Err(loc.new_unexpected_token_error(t.clone())),
    }
}

fn parse_op<'i>(input: &mut Parser<'i, '_>) -> Result<MediaOp, ParseError<'i, ()>> {
    let loc = input.current_source_location();
    let first = match input.next()? {
        Token::Delim(c) => *c,
        t => return Err(loc.new_unexpected_token_error(t.clone())),
    };
    let or_equal = input.try_parse(|i| i.expect_delim('=')).is_ok();
    match (first, or_equal) {
        ('<', false) => Ok(MediaOp::Lt),
        ('<', true) => Ok(MediaOp::Le),
        ('>', false) => Ok(MediaOp::Gt),
        ('>', true) => Ok(MediaOp::Ge),
        ('=', false) => Ok(MediaOp::Eq),
        _ => Err(input.new_custom_error(())),
    }
}

fn parse_condition<'i>(input: &mut Parser<'i, '_>) -> Result<MediaCondition, ParseError<'i, ()>> {
    let name = input.expect_ident()?.to_ascii_lowercase();
    let cond = if let Some(rest) = name.strip_prefix("min-") {
        let feature = parse_feature(rest, input)?;
        input.expect_colon()?;
        MediaCondition {
            feature,
            op: MediaOp::Ge,
            value: parse_value(input)?,
        }
    } else if let Some(rest) = name.strip_prefix("max-") {
        let feature = parse_feature(rest, input)?;
        input.expect_colon()?;
        MediaCondition {
            feature,
            op: MediaOp::Le,
            value: parse_value(input)?,
        }
    } else {
        let feature = parse_feature(&name, input)?;
        let op = parse_op(input)?;
        MediaCondition {
            feature,
            op,
            value: parse_value(input)?,
        }
    };
    input.expect_exhausted()?;
    Ok(cond)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cssparser::ParserInput;

    fn parse(s: &str) -> Option<MediaQuery> {
        let mut pi = ParserInput::new(s);
        let mut p = Parser::new(&mut pi);
        p.parse_entirely(MediaQuery::parse).ok()
    }

    fn cond(feature: MediaFeature, op: MediaOp, value: u16) -> MediaCondition {
        MediaCondition { feature, op, value }
    }

    #[test]
    fn parses_range_operators() {
        use MediaFeature::*;
        use MediaOp::*;
        for (src, op) in [
            ("(width < 70)", Lt),
            ("(width <= 70)", Le),
            ("(width > 70)", Gt),
            ("(width >= 70)", Ge),
            ("(width = 70)", Eq),
        ] {
            assert_eq!(
                parse(src).unwrap().conditions,
                vec![cond(Width, op, 70)],
                "{src}"
            );
        }
    }

    #[test]
    fn parses_min_max_and_conjunction() {
        let q = parse("(min-width: 70) and (max-height: 30)").unwrap();
        assert_eq!(
            q.conditions,
            vec![
                cond(MediaFeature::Width, MediaOp::Ge, 70),
                cond(MediaFeature::Height, MediaOp::Le, 30),
            ]
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("(depth < 3)").is_none());
        assert!(parse("(width < wide)").is_none());
        assert!(parse("(width < 70) or (height > 3)").is_none());
        assert!(parse("width < 70").is_none());
    }

    #[test]
    fn matches_against_terminal_size() {
        let q = parse("(width < 70) and (height >= 20)").unwrap();
        assert!(q.matches(69, 20));
        assert!(!q.matches(70, 20));
        assert!(!q.matches(69, 19));
    }
}
