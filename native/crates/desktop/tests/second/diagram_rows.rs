use dawsha_desktop::diagram_rows::*;

const AWKWARD: &[&str] = &[
    "",
    " ",
    "  padded  ",
    "say \"hi\"",
    "a[b]{c}(d)",
    "([x])",
    "a|b||c",
    "one; two;",
    "#1 #quot; #35; C#",
    "key: value: more",
    "A --> B -->> C",
    "<b>x</b> <br/> </i>",
    "a\\nb \\ c",
    "50% 100%% %%{init}%%",
    "$5 $$x$$",
    "`**md**`",
    "`",
    "x@{ \"type\": \"db\" }",
    "Ahmed as Ali as",
    "مرحبا بالعالم: \"نعم\"",
    "#8203;",
    "\u{200b}",
    "& &amp; 'q'",
    "end",
];

fn long() -> String {
    "a very long name ".repeat(60)
}

fn values() -> Vec<String> {
    AWKWARD
        .iter()
        .map(|s| s.to_string())
        .chain([long()])
        .collect()
}

fn sequence(text: &str) -> Rows {
    let person = |id: &str, actor| Person {
        id: id.into(),
        name: text.into(),
        actor,
    };
    let message = |from: &str, to: &str, dashed| Step::Message {
        from: from.into(),
        to: to.into(),
        dashed,
        text: text.into(),
    };
    let note = |over: &[&str]| Step::Note {
        over: over.iter().map(|s| s.to_string()).collect(),
        text: text.into(),
    };
    Rows::Sequence(Sequence {
        people: vec![person("a", true), person("b", false)],
        steps: vec![
            message("a", "b", false),
            message("b", "b", true),
            note(&["a"]),
            note(&["a", "b"]),
            note(&[]),
        ],
    })
}

fn flow(text: &str, across: bool) -> Rows {
    let arrow = |to: &str| Arrow {
        to: to.into(),
        label: text.into(),
    };
    let node = |id: &str, shape, arrows| Node {
        id: id.into(),
        shape,
        text: text.into(),
        arrows,
    };
    Rows::Flow(Flow {
        across,
        nodes: vec![
            node("a", Shape::Step, vec![arrow("c"), arrow("a")]),
            node("b", Shape::Question, vec![arrow("a")]),
            node("c", Shape::Round, vec![]),
        ],
    })
}

fn draws(rows: &Rows) -> String {
    let text = print(rows);
    mermaid_svg::render_with(&text, &mermaid_svg::Theme::default())
        .unwrap_or_else(|error| panic!("{error}\n{text}"))
}

fn round_trip(rows: &Rows) {
    let text = print(rows);
    assert_eq!(read(&text).as_ref(), Ok(rows), "{text}");
}

#[test]
fn awkward_values_come_back_the_same_and_still_draw() {
    for value in values() {
        for rows in [sequence(&value), flow(&value, false), flow(&value, true)] {
            round_trip(&rows);
            draws(&rows);
        }
    }
    round_trip(&Rows::Sequence(Sequence {
        people: vec![],
        steps: vec![],
    }));
    round_trip(&Rows::Flow(Flow {
        across: false,
        nodes: vec![],
    }));
}

#[test]
fn line_breaks_become_spaces() {
    let back = read(&print(&flow("one\r\ntwo\nthree", false)));
    assert_eq!(back, Ok(flow("one  two three", false)));
}

#[test]
fn the_drawing_shows_the_typed_text() {
    let typed = "a \"q\" #1; x|y <b> c\\n $$d$$ 100%% e@{f}";
    let shown = "a &quot;q&quot; #1; x|y &lt;b&gt; c\\n $$d$$ 100%% e@{f}";
    for rows in [sequence(typed), flow(typed, false)] {
        let svg = draws(&rows);
        assert!(svg.matches(shown).count() >= 3, "{svg}");
        assert!(!svg.contains("#quot;") && !svg.contains("#35;"), "{svg}");
    }
}

#[test]
fn common_ways_of_writing_are_read() {
    let text = "\u{feff}\r\n sequenceDiagram\r\n\r\n  A->>Bob: hi\r\n  actor Bob as Robert\r\n  Bob -->> A : yes\r\n  note over A , Bob: both\r\n";
    let Ok(Rows::Sequence(seq)) = read(text) else {
        panic!("{:?}", read(text))
    };
    let people: Vec<_> = seq
        .people
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str(), p.actor))
        .collect();
    assert_eq!(people, [("A", "A", false), ("Bob", "Robert", true)]);
    assert_eq!(seq.steps.len(), 3);

    let text = "graph LR; A[Start]-->B{Ok?};\n B -- --> C\n";
    assert_eq!(read(text).map_err(|e| e.line), Err(2));

    let text =
        "flowchart TB\nA([Go]) --> B{\"Ok?\"} -->|yes| C; C-->|\"a;b\"| D[ Done ]\nB --> |no| A\nD";
    let Ok(Rows::Flow(flow)) = read(text) else {
        panic!("{:?}", read(text))
    };
    assert!(!flow.across);
    let nodes: Vec<_> = flow
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.shape, n.text.as_str(), n.arrows.len()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("A", Shape::Round, "Go", 1),
            ("B", Shape::Question, "Ok?", 2),
            ("C", Shape::Step, "C", 1),
            ("D", Shape::Step, "Done", 0),
        ]
    );
    assert_eq!(flow.nodes[2].arrows[0].label, "a;b");
    for header in ["graph", "flowchart TD", "graph TD;", "flowchart LR"] {
        assert!(read(header).is_ok(), "{header}");
    }
}

#[test]
fn everything_else_names_its_line() {
    let sequence = [
        "alt ok",
        "else",
        "loop every day",
        "par x",
        "opt x",
        "end",
        "rect rgb(1,2,3)",
        "box Team",
        "autonumber",
        "activate A",
        "A->>+B: x",
        "A->B: x",
        "A-xB: x",
        "A-)B: x",
        "A<<->>B: x",
        "A->>B",
        "A->>B: x %% why",
        "A->>B: a; B->>A: b",
        "A->>B: a<br/>b",
        "A->>B: a\\nb",
        "A->>B: #infin;",
        "%% note",
        "%%{init: {}}%%",
        "title Login",
        "Note left of A: x",
        "Note right of A: x",
        "participant A@{ \"type\": \"database\" }",
        "participant end",
        "create participant C",
        "link A: Docs @ https://example.test",
        "Alice Smith->>B: x",
    ];
    for line in sequence {
        let error = read(&format!("sequenceDiagram\n\n{line}\n")).expect_err(line);
        assert_eq!(error.line, 3, "{line}: {}", error.reason);
        assert!(!error.reason.is_empty());
    }
    let flow = [
        "subgraph one",
        "end",
        "style A fill:#f00",
        "classDef big font-size:20px",
        "class A big",
        "linkStyle 0 stroke:red",
        "click A href \"x\"",
        "direction LR",
        "%% note",
        "A --- B",
        "A -.-> B",
        "A ==> B",
        "A --o B",
        "A ---> B",
        "A <--> B",
        "A -- yes --> B",
        "A & B --> C",
        "A((round))",
        "A[(db)]",
        "A[[sub]]",
        "A{{hex}}",
        "A>flag]",
        "A(soft)",
        "A@{ shape: cloud }",
        "A:::big",
        "A[one<br>two]",
        "A[f(x)]",
        "A[\"`**b**`\"]",
        "A[open",
        "A-->",
        "A[x] %% why",
        "A[one]; A[two]",
        "my-node --> B",
    ];
    for line in flow {
        let error = read(&format!("flowchart TD\n\n{line}\n")).expect_err(line);
        assert_eq!(error.line, 3, "{line}: {}", error.reason);
    }
    for header in [
        "",
        "pie",
        "flowchart RL",
        "graph BT",
        "---\ntitle: x\n---",
        "classDiagram",
    ] {
        assert_eq!(read(header).expect_err(header).line, 1, "{header}");
    }
    assert_eq!(read("flowchart TD\n%% hi").unwrap_err().reason, "a comment");
}

#[test]
fn size_is_bounded() {
    let big = format!("flowchart TD\n{}", "x".repeat(20_001));
    assert!(read(&big).unwrap_err().reason.contains("20,000"));
    let many: String = (0..401).map(|i| format!("n{i}\n")).collect();
    assert!(read(&format!("flowchart TD\n{many}")).is_err());
    let many = "a->>b: x\n".repeat(401);
    assert!(read(&format!("sequenceDiagram\n{many}")).is_err());
    let chain = format!("graph TD\nA{}", "-->A".repeat(4_900));
    assert!(read(&chain).is_ok());
}

#[test]
fn new_ids_are_safe_and_unique() {
    assert_eq!(new_id(&[], "Web server"), "Web_server");
    assert_eq!(new_id(&["Bob"], "Bob"), "Bob2");
    assert_eq!(new_id(&["n"], "مرحبا"), "n2");
    assert_eq!(new_id(&[], "42"), "n42");
    for word in ["end", "Graph", "participant", "subgraphs", "o", "x"] {
        let id = new_id(&[], word);
        assert_ne!(id.to_lowercase(), word.to_lowercase());
        assert!(!id.to_lowercase().starts_with("subgraph"), "{id}");
    }
    assert!(new_id(&[], &long()).len() <= 30);
}

struct Seed(u64);

impl Seed {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn text(&mut self) -> String {
        const PIECES: &[&str] = &[
            "a", "n", "br", " ", "\"", "#", ";", "35", "quot", "|", "[", "]", "(", ")", "{", "}",
            "<", ">", "-", "%", "$", "`", "\\", "@", ":", ",", "&", "/", "=", "ع", "as", "end",
        ];
        (0..self.below(14))
            .map(|_| PIECES[self.below(PIECES.len())])
            .collect()
    }
}

#[test]
fn generated_values_round_trip() {
    let mut seed = Seed(0x9E37_79B9_7F4A_7C15);
    for round in 0..300 {
        let mut rows = if round % 2 == 0 {
            sequence("")
        } else {
            flow("", round % 4 == 1)
        };
        match &mut rows {
            Rows::Sequence(s) => {
                s.people.iter_mut().for_each(|p| p.name = seed.text());
                s.steps.iter_mut().for_each(|step| match step {
                    Step::Message { text, .. } | Step::Note { text, .. } => *text = seed.text(),
                });
            }
            Rows::Flow(f) => f.nodes.iter_mut().for_each(|n| {
                n.text = seed.text();
                n.arrows.iter_mut().for_each(|a| a.label = seed.text());
            }),
        }
        round_trip(&rows);
        draws(&rows);
        let noise = format!("{}\n{}", print(&rows), seed.text());
        let _ = read(&noise);
    }
}
