use dawsha_core::queue::{ByteQueue, Full};

#[test]
fn pushes_until_the_byte_limit() {
    let mut q = ByteQueue::new(10);
    assert_eq!(q.push(b"hello".to_vec()), Ok(()));
    assert_eq!(q.push(b"world".to_vec()), Ok(()));
    assert_eq!(q.len_bytes(), 10);
    assert_eq!(q.remaining(), 0);
}

#[test]
fn refuses_when_full_and_gives_the_chunk_back() {
    let mut q = ByteQueue::new(8);
    q.push(b"12345".to_vec()).unwrap();
    assert_eq!(q.push(b"6789".to_vec()), Err(Full(b"6789".to_vec())));
    assert_eq!(q.len_bytes(), 5);
}

#[test]
fn a_chunk_larger_than_the_limit_is_accepted_only_into_an_empty_queue() {
    let mut q = ByteQueue::new(4);
    assert_eq!(q.push(b"0123456789".to_vec()), Ok(()));
    assert_eq!(q.push(b"x".to_vec()), Err(Full(b"x".to_vec())));
}

#[test]
fn pop_is_fifo_and_frees_space() {
    let mut q = ByteQueue::new(10);
    q.push(b"ab".to_vec()).unwrap();
    q.push(b"cd".to_vec()).unwrap();
    assert_eq!(q.pop(), Some(b"ab".to_vec()));
    assert_eq!(q.len_bytes(), 2);
    assert_eq!(q.pop(), Some(b"cd".to_vec()));
    assert_eq!(q.pop(), None);
    assert!(q.is_empty());
}

#[test]
fn drain_coalesced_joins_chunks_up_to_a_limit_without_splitting() {
    let mut q = ByteQueue::new(100);
    for c in [&b"aa"[..], b"bbb", b"cccc"] {
        q.push(c.to_vec()).unwrap();
    }
    assert_eq!(q.drain_coalesced(6), b"aabbb".to_vec());
    assert_eq!(q.drain_coalesced(1), b"cccc".to_vec());
    assert_eq!(q.drain_coalesced(10), Vec::<u8>::new());
}

#[test]
fn empty_chunks_are_ignored() {
    let mut q = ByteQueue::new(4);
    assert_eq!(q.push(Vec::new()), Ok(()));
    assert!(q.is_empty());
}
