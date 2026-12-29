//! D2 text to statements. What a name or a property means is up to [`super`].

/// Maps inside maps. Deeper text is refused, since reading it is recursive.
pub(super) const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Name {
    pub text: String,
    /// A quoted name is never a keyword.
    pub quoted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Text(String),
    /// `|md ... |`
    Block(String),
    List(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Edge {
    pub ends: [Vec<Name>; 2],
    /// Is there an arrow at the start and at the end?
    pub arrows: [bool; 2],
}

/// `path: value { block }`, or `path.(edges)[index].field: value { block }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Stmt {
    pub line: usize,
    pub path: Vec<Name>,
    pub edges: Vec<Edge>,
    pub index: Option<usize>,
    pub field: Vec<Name>,
    pub value: Option<Value>,
    pub block: Option<Vec<Stmt>>,
}

pub(super) fn parse(source: &str) -> Result<Vec<Stmt>, String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut p = Parser {
        rest: source,
        line: 1,
        group: false,
    };
    p.map(0)
}

pub(super) fn at(line: usize, what: impl std::fmt::Display) -> String {
    format!("Line {line}: {what}.")
}

struct Parser<'a> {
    rest: &'a str,
    line: usize,
    /// Inside the parentheses of `(a -> b)[0]`.
    group: bool,
}

type Res<T> = Result<T, String>;

fn escaped(c: char) -> char {
    match c {
        'n' => '\n',
        't' => '\t',
        c => c,
    }
}
fn blank(c: char) -> bool {
    c.is_whitespace() && c != '\n'
}

impl<'a> Parser<'a> {
    fn fail<T>(&self, what: impl std::fmt::Display) -> Res<T> {
        Err(at(self.line, what))
    }
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }
    fn second(&self) -> Option<char> {
        self.rest.chars().nth(1)
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.rest = &self.rest[c.len_utf8()..];
        self.line += (c == '\n') as usize;
        Some(c)
    }
    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.next();
        }
        found
    }
    /// Move past `len` bytes.
    fn skip(&mut self, len: usize) -> &'a str {
        let (gone, rest) = self.rest.split_at(len);
        self.line += gone.matches('\n').count();
        self.rest = rest;
        gone
    }
    /// Spaces on this line. A `\` at the end of a line joins it with the next.
    fn spaces(&mut self) {
        loop {
            while self.peek().is_some_and(blank) {
                self.next();
            }
            let joined = self.rest.strip_prefix('\\').is_some_and(|r| {
                let r = r.trim_start_matches(blank);
                r.starts_with('\n')
            });
            if !joined {
                return;
            }
            while self.next() != Some('\n') {}
        }
    }
    fn at_end(&self) -> bool {
        matches!(self.peek(), None | Some('\n' | ';' | '}' | '#'))
    }

    fn map(&mut self, depth: usize) -> Res<Vec<Stmt>> {
        let opened = self.line;
        let mut out = vec![];
        loop {
            match self.peek() {
                None if depth == 0 => return Ok(out),
                None => return Err(at(opened, "this `{` has no `}`")),
                Some(c) if c.is_whitespace() || c == ';' => {
                    self.next();
                }
                Some('#') => {
                    let len = self.rest.find('\n').unwrap_or(self.rest.len());
                    self.skip(len);
                }
                Some('}') if depth == 0 => return self.fail("this `}` closes nothing"),
                Some('}') => {
                    self.next();
                    return Ok(out);
                }
                Some(_) if self.rest.starts_with("\"\"\"") => {
                    let Some(len) = self.rest[3..].find("\"\"\"") else {
                        return self.fail("this block comment has no closing `\"\"\"`");
                    };
                    self.skip(len + 6);
                }
                Some(_) => {
                    out.push(self.statement(depth)?);
                    self.spaces();
                    if !self.at_end() {
                        let left: String = self.rest.chars().take(20).collect();
                        let left = left.lines().next().unwrap_or("");
                        return self.fail(format!("unexpected text `{left}`"));
                    }
                }
            }
        }
    }

    fn statement(&mut self, depth: usize) -> Res<Stmt> {
        for (start, what) in [
            ("...@", "imports are not supported"),
            ("@", "imports are not supported"),
            ("...${", "variables are not supported"),
            ("&", "filters are not supported"),
            ("!&", "filters are not supported"),
        ] {
            if self.rest.starts_with(start) {
                return self.fail(what);
            }
        }
        if let Some(inner) = self.rest.strip_prefix('[') {
            let inner = &inner[..inner.find([']', '{', ':']).unwrap_or(0)];
            if inner.contains([';', '\n']) {
                return self.fail("lists of names are not supported");
            }
        }
        let mut s = Stmt {
            line: self.line,
            ..Default::default()
        };
        let group = self.path(&mut s.path)?;
        if group {
            self.group = true;
            let mut first = vec![];
            if self.path(&mut first)? {
                return self.fail("a connection to a connection is not supported");
            }
            self.edges(first, &mut s.edges)?;
            self.group = false;
            self.spaces();
            if s.edges.is_empty() || !self.eat(')') {
                return self.fail("expected a connection in parentheses, such as `(a -> b)[0]`");
            }
            if self.eat('[') {
                s.index = Some(self.index()?);
            }
            self.spaces();
            if self.eat('.') {
                if s.index.is_none() {
                    return self.fail("say which connection is meant, such as `(a -> b)[0]`");
                }
                if self.path(&mut s.field)? {
                    return self.fail("unexpected `(`");
                }
            }
        } else if self.starts_edge() {
            let first = std::mem::take(&mut s.path);
            self.edges(first, &mut s.edges)?;
        }
        self.spaces();
        if self.eat(':') {
            self.spaces();
            if self.peek() != Some('{') {
                s.value = Some(self.value()?);
                self.spaces();
            }
        }
        if self.eat('{') {
            if depth >= MAX_DEPTH {
                return self.fail(format!("more than {MAX_DEPTH} levels of `{{`"));
            }
            s.block = Some(self.map(depth + 1)?);
        }
        Ok(s)
    }

    fn index(&mut self) -> Res<usize> {
        let end = self.rest.find([']', '\n']).unwrap_or(self.rest.len());
        let text = self.skip(end).trim();
        if text == "*" {
            return self.fail("globs (`*`) are not supported");
        }
        match text.parse() {
            Ok(n) if self.eat(']') => Ok(n),
            _ => self.fail("expected the number of a connection, such as `(a -> b)[0]`"),
        }
    }

    /// `a.b.c`. True when a `(` follows instead of the next name.
    fn path(&mut self, out: &mut Vec<Name>) -> Res<bool> {
        loop {
            self.spaces();
            if self.peek() == Some('(') {
                self.next();
                return Ok(true);
            }
            out.push(self.name()?);
            if out.len() > MAX_DEPTH {
                return self.fail(format!("more than {MAX_DEPTH} names in a row"));
            }
            self.spaces();
            if !self.eat('.') {
                return Ok(false);
            }
        }
    }

    fn name(&mut self) -> Res<Name> {
        let text = match self.peek() {
            Some(q @ ('"' | '\'')) => {
                let text = self.quoted(q, false)?;
                return Ok(Name { text, quoted: true });
            }
            Some('|') => self.block_string()?,
            _ => self.bare_name()?,
        };
        if text.is_empty() {
            return match self.peek() {
                Some(c) if c != '\n' => self.fail(format!("expected a name before `{c}`")),
                _ => self.fail("expected a name"),
            };
        }
        Ok(Name {
            text,
            quoted: false,
        })
    }

    fn starts_edge(&self) -> bool {
        match self.peek() {
            Some('-') => matches!(self.second(), Some('-' | '>')),
            Some('<') => matches!(self.second(), Some('-' | '>')),
            _ => false,
        }
    }
    /// Does the `)` here end `(a -> b)`, rather than belong to a name like `get()`?
    fn closes_group(&self) -> bool {
        let after = self.rest[1..].trim_start_matches(blank);
        after.is_empty() || after.starts_with(['\n', ';', '#', '{', '}', '[', ']', ':', '.'])
    }

    fn bare_name(&mut self) -> Res<String> {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            match c {
                '\n' | ';' | '{' | '}' | '#' | ':' | '.' => break,
                '-' | '<' if self.starts_edge() => break,
                ')' if self.group && self.closes_group() => break,
                '*' => return self.fail("globs (`*`) are not supported; quote a name with a `*`"),
                '\\' => {
                    self.escape(&mut out)?;
                    continue;
                }
                _ => out.push(c),
            }
            self.next();
        }
        Ok(out.trim_end().to_string())
    }

    /// `\n`, `\#`, or a line that goes on in the next one.
    fn escape(&mut self, out: &mut String) -> Res<()> {
        self.next();
        match self.next() {
            None => self.fail("nothing follows this `\\`"),
            Some('\n') => {
                self.spaces();
                Ok(())
            }
            Some('\r') if self.eat('\n') => {
                self.spaces();
                Ok(())
            }
            Some(c) => {
                out.push(escaped(c));
                Ok(())
            }
        }
    }

    fn edges(&mut self, mut from: Vec<Name>, out: &mut Vec<Edge>) -> Res<()> {
        loop {
            self.spaces();
            if !self.starts_edge() {
                return Ok(());
            }
            let start = self.eat('<');
            let mut shaft = 0;
            loop {
                while self.eat('-') {
                    shaft += 1;
                }
                let before = self.rest.len();
                if self.peek() == Some('\\') {
                    self.spaces();
                }
                if self.rest.len() == before || self.peek() != Some('-') {
                    break;
                }
            }
            let end = self.eat('>');
            if shaft == 0 {
                return self.fail("write `<->` for a connection with two arrows");
            }
            self.spaces();
            if self.at_end() || self.peek() == Some(':') {
                return self.fail("this connection leads nowhere");
            }
            if self.rest.starts_with('[') && !self.group {
                return self.fail("lists of names are not supported");
            }
            let mut to = vec![];
            if self.path(&mut to)? {
                return self.fail("a connection to a connection is not supported");
            }
            out.push(Edge {
                ends: [from, to.clone()],
                arrows: [start, end],
            });
            from = to;
        }
    }

    fn value(&mut self) -> Res<Value> {
        match self.peek() {
            Some('[') => self.list(),
            Some('@') => self.fail("imports are not supported"),
            Some('|') => Ok(Value::Block(self.block_string()?)),
            Some(q @ ('"' | '\'')) => Ok(Value::Text(self.quoted(q, true)?)),
            _ => {
                let text = self.bare_value(false)?;
                match text.to_ascii_lowercase().as_str() {
                    "" => self.fail("a value is missing after `:`"),
                    word @ ("null" | "suspend" | "unsuspend") => self.fail(format!(
                        "`{word}` is not supported; quote it to use it as text"
                    )),
                    _ => Ok(Value::Text(text)),
                }
            }
        }
    }

    fn no_variable(&self) -> Res<()> {
        match self.rest.starts_with("${") {
            true => self.fail("variables (`${...}`) are not supported"),
            false => Ok(()),
        }
    }

    fn bare_value(&mut self, in_list: bool) -> Res<String> {
        let mut out = String::new();
        // `fill: #f00` is a colour, `label: # note` a comment.
        if !in_list && self.peek() == Some('#') {
            match self.second() {
                Some(c) if !c.is_whitespace() && !"#;{}".contains(c) => {
                    out.push('#');
                    self.next();
                }
                _ => return Ok(out),
            }
        }
        while let Some(c) = self.peek() {
            match c {
                '\n' | ';' | '{' | '}' | '#' => break,
                ']' if in_list => break,
                '$' => self.no_variable()?,
                '\\' => {
                    self.escape(&mut out)?;
                    continue;
                }
                _ => {}
            }
            out.push(c);
            self.next();
        }
        Ok(out.trim_end().to_string())
    }

    fn quoted(&mut self, quote: char, is_value: bool) -> Res<String> {
        self.next();
        let mut out = String::new();
        loop {
            match self.peek() {
                None | Some('\n') => {
                    return self.fail(format!("this text has no closing `{quote}`"));
                }
                Some(c) if c == quote => {
                    self.next();
                    // `''` is a quote inside single quotes.
                    if quote == '\'' && self.eat('\'') {
                        out.push('\'');
                        continue;
                    }
                    return Ok(out);
                }
                Some('\\') if quote == '"' => {
                    self.next();
                    match self.next() {
                        Some('\n') | None => {}
                        Some(c) => out.push(escaped(c)),
                    }
                    continue;
                }
                Some('$') if quote == '"' && is_value => self.no_variable()?,
                _ => {}
            }
            out.extend(self.next());
        }
    }

    /// `|md ... |`, with any other signs after the first bar as a longer fence.
    fn block_string(&mut self) -> Res<String> {
        let opened = self.line;
        self.next();
        let head = self.rest.find(char::is_whitespace);
        let head = self.skip(head.unwrap_or(self.rest.len()));
        let tag = head.find(|c: char| c.is_alphanumeric() || c == '_');
        let close = format!("{}|", &head[..tag.unwrap_or(head.len())]);
        let Some(len) = self.rest.find(&close) else {
            let what = format!("this block of text has no closing `{close}`");
            return Err(at(opened, what));
        };
        let body = self.skip(len);
        self.skip(close.len());
        let body = match body.split_once('\n') {
            Some((first, rest)) if first.trim().is_empty() => rest,
            _ => body.trim_start(),
        };
        let lines = || body.lines().filter(|l| !l.trim().is_empty());
        let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
        let shared = lines().map(indent).min().unwrap_or(0);
        let lines = body
            .lines()
            .map(|l| l.get(shared..).unwrap_or("").trim_end());
        Ok(lines.collect::<Vec<_>>().join("\n").trim_end().to_string())
    }

    fn list(&mut self) -> Res<Value> {
        let opened = self.line;
        self.next();
        let mut out = vec![];
        loop {
            match self.peek() {
                None => return Err(at(opened, "this `[` has no `]`")),
                Some(']') => {
                    self.next();
                    return Ok(Value::List(out));
                }
                Some('#') => {
                    let len = self.rest.find('\n').unwrap_or(self.rest.len());
                    self.skip(len);
                }
                Some(c) if c.is_whitespace() || c == ';' => {
                    self.next();
                }
                Some('[' | '{' | '}' | '@') => {
                    return self.fail("only plain values can be in a list");
                }
                Some(q @ ('"' | '\'')) => out.push(self.quoted(q, true)?),
                Some('|') => out.push(self.block_string()?),
                Some(_) => out.push(self.bare_value(true)?),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &[Name]) -> String {
        let names: Vec<&str> = path.iter().map(|n| n.text.as_str()).collect();
        names.join("/")
    }
    fn one(source: &str) -> Stmt {
        let mut all = parse(source).unwrap();
        assert_eq!(all.len(), 1, "{source}");
        all.remove(0)
    }
    fn value(source: &str) -> String {
        match one(source).value.unwrap() {
            Value::Text(t) | Value::Block(t) => t,
            v => panic!("{v:?}"),
        }
    }

    #[test]
    fn names_keep_what_is_not_syntax() {
        for (source, want) in [
            ("a.b c.d", "a/b c/d"),
            ("'a.b'.\"c: d\"", "a.b/c: d"),
            ("load-balancer", "load-balancer"),
            ("a - b", "a - b"),
            ("get(id int)", "get(id int)"),
            ("a\\.b", "a.b"),
            ("queue[1]", "queue[1]"),
            ("Khách hàng", "Khách hàng"),
            ("x # note", "x"),
        ] {
            assert_eq!(text(&one(source).path), want, "{source}");
        }
    }

    #[test]
    fn values() {
        for (source, want) in [
            ("a: b: c", "b: c"),
            ("a: it's # note", "it's"),
            ("a: #f00", "#f00"),
            ("a: \"x # y; z\"", "x # y; z"),
            ("a: 'it''s ${x}'", "it's ${x}"),
            ("a: one\\ntwo", "one\ntwo"),
            ("a: one \\\n   two", "one two"),
            ("a: |md\n  # Title\n    text\n|", "# Title\n  text"),
            ("a: ||go x | y ||", "x | y"),
            ("a: |`md a || b `|", "a || b"),
        ] {
            assert_eq!(value(source), want, "{source}");
        }
        let list = one("a: [one; \"two; 2\"\n three]").value;
        let want = ["one", "two; 2", "three"].map(String::from).to_vec();
        assert_eq!(list, Some(Value::List(want)));
    }

    #[test]
    fn connections() {
        let s = one("a.b -> c <- d <-> e -- f ---> g: label { style.stroke: red }");
        let arrows: Vec<_> = s.edges.iter().map(|e| e.arrows).collect();
        let (yes, no) = (true, false);
        assert_eq!(
            arrows,
            [[no, yes], [yes, no], [yes, yes], [no, no], [no, yes]]
        );
        assert_eq!(text(&s.edges[0].ends[0]), "a/b");
        assert_eq!(text(&s.edges[4].ends[1]), "g");
        assert_eq!(s.value, Some(Value::Text("label".into())));
        assert_eq!(s.block.unwrap().len(), 1);

        let s = one("x.(a -> get())[1].style.stroke: red");
        assert_eq!((text(&s.path), s.index), ("x".into(), Some(1)));
        assert_eq!(text(&s.edges[0].ends[1]), "get()");
        assert_eq!(text(&s.field), "style/stroke");
    }

    #[test]
    fn statements_and_comments() {
        let source = "# one\na; b: { c; d } # two\n\"\"\"\nx -> y\n\"\"\"\ne\n";
        let all = parse(source).unwrap();
        let lines: Vec<_> = all.iter().map(|s| (text(&s.path), s.line)).collect();
        let want = [("a", 2), ("b", 2), ("e", 6)].map(|(n, l)| (n.to_string(), l));
        assert_eq!(lines, want);
        assert_eq!(parse("a -> b\r\nc: d\r\n").unwrap().len(), 2);
    }

    #[test]
    fn errors_name_the_line() {
        for (source, want) in [
            ("a\nb: {\n c\n", "Line 2: this `{` has no `}`."),
            ("a\n}", "Line 2: this `}` closes nothing."),
            ("a:\nb", "Line 1: a value is missing after `:`."),
            ("a\nb ->", "Line 2: this connection leads nowhere."),
            ("a: 'x", "Line 1: this text has no closing `'`."),
            (
                "\na: |md\n x",
                "Line 2: this block of text has no closing `|`.",
            ),
            ("a: \"b\" c", "Line 1: unexpected text `c`."),
            ("a: ${b}", "Line 1: variables (`${...}`) are not supported."),
            ("...@base", "Line 1: imports are not supported."),
            ("a: @base", "Line 1: imports are not supported."),
            ("*.style.fill: red", "globs (`*`) are not supported"),
            ("(a -> b)[*]: x", "Line 1: globs (`*`) are not supported."),
            ("&shape: x", "Line 1: filters are not supported."),
            ("a: null", "Line 1: `null` is not supported"),
            ("[a; b] -> c", "Line 1: lists of names are not supported."),
            ("c -> [a; b]", "Line 1: lists of names are not supported."),
            (
                "(a -> b).style.stroke: red",
                "say which connection is meant",
            ),
            ("-> b", "Line 1: expected a name before `-`."),
        ] {
            let e = parse(source).unwrap_err();
            assert!(e.contains(want), "{source}: {e}");
        }
        let deep = "a: {".repeat(100_000);
        assert!(parse(&deep).unwrap_err().contains("levels"));
        let long = "a.".repeat(100_000);
        assert!(parse(&long).unwrap_err().contains("in a row"));
    }
}
