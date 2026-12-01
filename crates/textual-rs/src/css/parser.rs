//! TCSS stylesheet parser built on cssparser.

use cssparser::{
    AtRuleParser, CowRcStr, ParseError, Parser, ParserInput, QualifiedRuleParser, StyleSheetParser,
};

use crate::css::media::MediaQuery;

use crate::css::property::{parse_declaration_block, PropertyParseError};
use crate::css::selector::{Selector, SelectorParseError, SelectorParser};
use crate::css::types::Declaration;

/// A parsed TCSS rule: a selector list + declaration block.
#[derive(Debug, Clone)]
pub struct Rule {
    /// The list of selectors this rule applies to.
    pub selectors: Vec<Selector>,
    /// The property declarations to apply when the selectors match.
    pub declarations: Vec<Declaration>,
    /// The `@media` query this rule sits inside, if any. The rule only takes
    /// part in the cascade while the query matches the terminal size.
    pub media: Option<MediaQuery>,
}

/// Custom parse error for TCSS.
#[derive(Debug, Clone)]
pub enum TcssParseError {
    /// The selector string could not be parsed.
    InvalidSelector(String),
    /// An unrecognized CSS property was encountered.
    InvalidProperty(String),
    /// A property value could not be parsed.
    InvalidValue(String),
    /// An `@media` query could not be parsed.
    InvalidMediaQuery,
    /// An at-rule other than `@media`.
    UnsupportedAtRule(String),
}

impl From<SelectorParseError> for TcssParseError {
    fn from(e: SelectorParseError) -> Self {
        TcssParseError::InvalidSelector(e.0)
    }
}

impl From<PropertyParseError> for TcssParseError {
    fn from(e: PropertyParseError) -> Self {
        match e {
            PropertyParseError::UnknownProperty(s) => TcssParseError::InvalidProperty(s),
            PropertyParseError::InvalidValue(s) => TcssParseError::InvalidValue(s),
        }
    }
}

/// Rule parser for the TCSS stylesheet parser.
#[derive(Default)]
pub struct TcssRuleParser {
    /// Errors from rules nested inside `@media` blocks.
    errors: Vec<String>,
}

fn format_error(e: &ParseError<'_, TcssParseError>, slice: &str) -> String {
    // loc.line is 0-indexed; add 1 for human-readable line numbers
    format!(
        "CSS parse error at line {}, column {}: {:?} (near {:?})",
        e.location.line + 1,
        e.location.column,
        e.kind,
        slice
    )
}

impl<'i> AtRuleParser<'i> for TcssRuleParser {
    type Prelude = MediaQuery;
    type AtRule = Vec<Rule>;
    type Error = TcssParseError;

    fn parse_prelude<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::Prelude, ParseError<'i, Self::Error>> {
        if !name.eq_ignore_ascii_case("media") {
            return Err(input.new_custom_error(TcssParseError::UnsupportedAtRule(name.to_string())));
        }
        MediaQuery::parse(input)
            .map_err(|_| input.new_custom_error(TcssParseError::InvalidMediaQuery))
    }

    fn parse_block<'t>(
        &mut self,
        prelude: Self::Prelude,
        _start: &cssparser::ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::AtRule, ParseError<'i, Self::Error>> {
        let mut rules = Vec::new();
        let mut errors = Vec::new();
        for result in StyleSheetParser::new(input, self) {
            match result {
                Ok(nested) => rules.extend(nested),
                Err((e, slice)) => errors.push(format_error(&e, slice)),
            }
        }
        self.errors.append(&mut errors);
        // Nested @media blocks: both queries must match.
        for rule in &mut rules {
            rule.media = Some(match rule.media.take() {
                Some(mut inner) => {
                    let mut conditions = prelude.conditions.clone();
                    conditions.append(&mut inner.conditions);
                    MediaQuery { conditions }
                }
                None => prelude.clone(),
            });
        }
        Ok(rules)
    }
}

impl<'i> QualifiedRuleParser<'i> for TcssRuleParser {
    type Prelude = Vec<Selector>;
    type QualifiedRule = Vec<Rule>;
    type Error = TcssParseError;

    fn parse_prelude<'t>(
        &mut self,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::Prelude, ParseError<'i, Self::Error>> {
        SelectorParser::parse_selector_list(input).map_err(|e| e.into::<TcssParseError>())
    }

    fn parse_block<'t>(
        &mut self,
        prelude: Self::Prelude,
        _start: &cssparser::ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::QualifiedRule, ParseError<'i, Self::Error>> {
        let declarations =
            parse_declaration_block(input).map_err(|e| e.into::<TcssParseError>())?;
        Ok(vec![Rule {
            selectors: prelude,
            declarations,
            media: None,
        }])
    }
}

/// Parse a TCSS stylesheet string into rules and error messages.
///
/// Returns `(rules, errors)` where errors contain line-number information.
pub fn parse_stylesheet(css: &str) -> (Vec<Rule>, Vec<String>) {
    let mut input = ParserInput::new(css);
    let mut parser = Parser::new(&mut input);
    let mut rule_parser = TcssRuleParser::default();

    let mut rules = Vec::new();
    let mut errors = Vec::new();

    for result in StyleSheetParser::new(&mut parser, &mut rule_parser) {
        match result {
            Ok(parsed) => rules.extend(parsed),
            Err((e, slice)) => errors.push(format_error(&e, slice)),
        }
    }
    errors.append(&mut rule_parser.errors);

    (rules, errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::selector::Selector;
    use crate::css::types::{TcssColor, TcssValue};

    #[test]
    fn parse_stylesheet_single_rule() {
        let (rules, errors) = parse_stylesheet("Button { color: red; }");
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].selectors,
            vec![Selector::Type("Button".to_string())]
        );
        assert_eq!(rules[0].declarations.len(), 1);
        assert_eq!(rules[0].declarations[0].property, "color");
        assert!(matches!(
            rules[0].declarations[0].value,
            TcssValue::Color(TcssColor::Rgb(255, 0, 0))
        ));
    }

    #[test]
    fn parse_stylesheet_three_rules() {
        let css = r#"
            Button { color: red; }
            .active { display: block; }
            #sidebar { width: 20; }
        "#;
        let (rules, errors) = parse_stylesheet(css);
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
        assert_eq!(rules.len(), 3);
    }

    #[test]
    fn parse_stylesheet_syntax_error_collects_line_number() {
        // Second rule has a syntax error (invalid selector with $)
        let css = r#"Button { color: red; }
$invalid { color: blue; }
Label { display: flex; }"#;
        let (rules, errors) = parse_stylesheet(css);
        // Valid rules should still be parsed
        assert!(!errors.is_empty(), "expected at least one error");
        // Error should contain line info
        assert!(
            errors[0].contains("line 2") || errors[0].contains("2"),
            "error should mention line number: {}",
            errors[0]
        );
        // The valid rules before/after the error should still be parsed
        assert!(
            !rules.is_empty(),
            "should have parsed at least one valid rule"
        );
    }

    #[test]
    fn parse_stylesheet_empty_returns_empty() {
        let (rules, errors) = parse_stylesheet("");
        assert!(rules.is_empty());
        assert!(errors.is_empty());
    }

    #[test]
    fn parse_stylesheet_multiple_declarations() {
        let css = "Button { color: red; display: block; opacity: 0.5; }";
        let (rules, errors) = parse_stylesheet(css);
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].declarations.len(), 3);
    }

    #[test]
    fn parse_media_block_tags_nested_rules() {
        let css = r#"
            Button { color: red; }
            @media (width < 70) {
                Button { color: blue; }
                .sidebar { display: none; }
            }
        "#;
        let (rules, errors) = parse_stylesheet(css);
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
        assert_eq!(rules.len(), 3);
        assert!(rules[0].media.is_none());
        let q = rules[1].media.as_ref().expect("media query on nested rule");
        assert!(q.matches(69, 24) && !q.matches(70, 24));
        assert_eq!(rules[2].media, rules[1].media);
    }

    #[test]
    fn parse_bad_media_query_is_error_but_rest_survives() {
        let css = "@media (depth < 3) { Button { color: blue; } }\nLabel { color: red; }";
        let (rules, errors) = parse_stylesheet(css);
        assert_eq!(errors.len(), 1, "{:?}", errors);
        assert_eq!(rules.len(), 1);
        assert!(rules[0].media.is_none());
    }
}
