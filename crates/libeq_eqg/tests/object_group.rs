use libeq_eqg::object_group::{self, ParseError, RecordKind};

#[test]
fn retains_order_offsets_and_uninterpreted_group_values() {
    let source = b"\t*BEGIN_OBJECTGROUP\r\n*BEGIN_OBJECT *NAME part\xff *NAME again\n\
                   *POSITION 1.25 -2 +3e0 *ROTATION bad 0 NaN *SCALE -0\n\
                   *FILE 0 Test.MOD *FILE model other.mod *END_OBJECT\r\n\
                   *BEGIN_OBJECT *END_OBJECT *END_OBJECTGROUP\0\xffextra";
    let doc = object_group::parse(source).unwrap();
    assert_eq!(doc.source().as_ptr(), source.as_ptr());
    assert_eq!(doc.nul_offset(), source.iter().position(|byte| *byte == 0));
    assert_eq!(doc.trailing_data(), Some(b"\xffextra".as_slice()));
    let records: Vec<_> = doc.records().collect();
    assert_eq!(records[0].key.byte_offset, 1);
    assert_eq!(records[0].key.raw, b"*BEGIN_OBJECTGROUP\r");
    let value = |start, raw: &[u8]| {
        assert_eq!(&source[start..start + raw.len()], raw);
    };
    assert_eq!(records.len(), 13);
    assert_eq!(records[0].kind, RecordKind::BeginGroup);
    assert_eq!(records[1].kind, RecordKind::BeginObject);
    let RecordKind::Name(first) = records[2].kind else {
        panic!("expected name")
    };
    let RecordKind::Name(second) = records[3].kind else {
        panic!("expected repeated name")
    };
    assert_eq!(first.bytes, b"part\xff");
    assert_eq!(second.bytes, b"again");
    value(first.byte_offset, first.raw);
    let RecordKind::Position(position) = records[4].kind else {
        panic!("expected position")
    };
    assert_eq!(
        position.map(|token| token.bytes),
        [b"1.25".as_slice(), b"-2", b"+3e0"]
    );
    let RecordKind::Rotation(rotation) = records[5].kind else {
        panic!("expected rotation")
    };
    assert_eq!(
        rotation.map(|token| token.bytes),
        [b"bad".as_slice(), b"0", b"NaN"]
    );
    let RecordKind::Scale(scale) = records[6].kind else {
        panic!("expected scale")
    };
    assert_eq!(scale.bytes, b"-0");
    let RecordKind::File(file) = records[7].kind else {
        panic!("expected file")
    };
    assert_eq!(
        file.map(|token| token.bytes),
        [b"0".as_slice(), b"Test.MOD"]
    );
    assert!(matches!(records[8].kind, RecordKind::File(_)));
    assert_eq!(records[9].kind, RecordKind::EndObject);
    assert_eq!(records[10].kind, RecordKind::BeginObject);
    assert_eq!(records[11].kind, RecordKind::EndObject);
    assert_eq!(records[12].kind, RecordKind::EndGroup);
    assert_eq!(doc.records().collect::<Vec<_>>(), records);
}

#[test]
fn checks_structure_scope_arity_and_complete_byte_budget() {
    let empty = b"*BEGIN_OBJECTGROUP *END_OBJECTGROUP";
    assert!(object_group::parse_with_limit(empty, empty.len()).is_ok());
    assert_eq!(
        object_group::parse_with_limit(empty, empty.len() - 1).unwrap_err(),
        ParseError::ByteLimit {
            len: empty.len(),
            limit: empty.len() - 1
        }
    );
    for source in [
        b"".as_slice(),
        b"EQOBG *BEGIN_OBJECTGROUP *END_OBJECTGROUP",
        b"*BEGIN_OBJECTGROUPS",
    ] {
        assert!(matches!(
            object_group::parse(source),
            Err(ParseError::MissingHeader { .. })
        ));
    }
    for source in [
        b"*BEGIN_OBJECTGROUP *NAME misplaced *END_OBJECTGROUP".as_slice(),
        b"*BEGIN_OBJECTGROUP *BEGIN_OBJECT *BEGIN_OBJECT *END_OBJECT",
        b"*BEGIN_OBJECTGROUP *BEGIN_AREA *END_AREA *END_OBJECTGROUP",
        b"*BEGIN_OBJECTGROUP *BEGIN_OBJECT *FILE 0 a.mod extra *END_OBJECT",
        b"*BEGIN_OBJECTGROUP *END_OBJECTGROUP *BEGIN_OBJECTGROUP",
    ] {
        assert!(matches!(
            object_group::parse(source),
            Err(ParseError::UnexpectedToken { .. })
        ));
    }
    let missing = b"*BEGIN_OBJECTGROUP *BEGIN_OBJECT *POSITION 0 0 *END_OBJECT";
    assert_eq!(
        object_group::parse(missing).unwrap_err(),
        ParseError::MissingValue { offset: 33 }
    );
    let truncated = b"*BEGIN_OBJECTGROUP *BEGIN_OBJECT\0*END_OBJECT *END_OBJECTGROUP";
    assert_eq!(
        object_group::parse(truncated).unwrap_err(),
        ParseError::Unclosed {
            expected: "*END_OBJECT",
            offset: 32
        }
    );
    assert!(matches!(
        object_group::parse(b"*BEGIN_OBJECTGROUP"),
        Err(ParseError::Unclosed {
            expected: "*END_OBJECTGROUP",
            ..
        })
    ));
}
