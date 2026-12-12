//! A reader for Valve's text KeyValues format, used by libraryfolders.vdf and appmanifest files.

#[derive(Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Section(Vec<(String, Value)>),
}

impl Value {
    /// Looks up a child by key, ignoring case like Steam does.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Section(entries) => entries
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value),
            Self::Text(_) => None,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Self::Text(text) => Some(text),
            Self::Section(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Self::Section(entries) => entries,
            Self::Text(_) => &[],
        }
    }
}

/// Parses a whole document into one root section. Bad input gives `None`.
pub fn parse(source: &str) -> Option<Value> {
    let mut tokens = Tokens {
        chars: source.chars().peekable(),
    };
    let entries = section(&mut tokens, true)?;
    Some(Value::Section(entries))
}

enum Token {
    Text(String),
    Open,
    Close,
}

struct Tokens<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Tokens<'_> {
    fn next(&mut self) -> Option<Option<Token>> {
        loop {
            match self.chars.peek()? {
                c if c.is_whitespace() => {
                    self.chars.next();
                }
                '/' => {
                    // Line comment.
                    for c in self.chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
        let token = match self.chars.next()? {
            '{' => Token::Open,
            '}' => Token::Close,
            '"' => {
                let mut text = String::new();
                loop {
                    match self.chars.next() {
                        None => return Some(None),
                        Some('"') => break,
                        Some('\\') => match self.chars.next() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some(other) => text.push(other),
                            None => return Some(None),
                        },
                        Some(c) => text.push(c),
                    }
                }
                Token::Text(text)
            }
            first => {
                let mut text = String::from(first);
                while let Some(&c) = self.chars.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    text.push(c);
                    self.chars.next();
                }
                Token::Text(text)
            }
        };
        Some(Some(token))
    }
}

fn section(tokens: &mut Tokens, root: bool) -> Option<Vec<(String, Value)>> {
    let mut entries = Vec::new();
    loop {
        let key = match tokens.next() {
            None if root => return Some(entries),
            None => return None,
            Some(None) => return None,
            Some(Some(Token::Close)) if !root => return Some(entries),
            Some(Some(Token::Text(key))) => key,
            Some(Some(_)) => return None,
        };
        let value = match tokens.next()?? {
            Token::Text(text) => Value::Text(text),
            Token::Open => Value::Section(section(tokens, false)?),
            Token::Close => return None,
        };
        entries.push((key, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_sections_and_escapes() {
        let document = parse(
            r#"
            // written by Steam
            "libraryfolders"
            {
                "0"
                {
                    "path"		"C:\\Program Files (x86)\\Steam"
                    "apps" { "570" "123" }
                }
            }"#,
        )
        .unwrap();
        let first = document.get("LibraryFolders").unwrap().get("0").unwrap();
        assert_eq!(first.text("path"), Some(r"C:\Program Files (x86)\Steam"));
        assert_eq!(first.get("apps").unwrap().text("570"), Some("123"));
    }

    #[test]
    fn rejects_unbalanced_input() {
        assert!(parse(r#""a" { "b" "c" "#).is_none());
        assert!(parse(r#""a" "#).is_none());
    }
}
