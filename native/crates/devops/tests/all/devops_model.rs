//! Shared DevOps helpers: criteria, closing keywords, Azure artifact links, HTML to text, encoding, votes, statuses and notices.

use dawsha_devops::provider::encode_component;

#[test]
fn encodes_like_encode_uri_component() {
    assert_eq!(encode_component("Project One/x"), "Project%20One%2Fx");
    assert_eq!(encode_component("a'b(c)!~*-_."), "a'b(c)!~*-_.");
    assert_eq!(encode_component("ü"), "%C3%BC");
}
