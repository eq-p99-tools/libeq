use libeq_eqg::water_dat::{self, ParseError, RecordKind};

#[test]
fn reads_sheet_and_material_sections_in_source_order() {
    use RecordKind::*;

    let input = b"*BEGIN_WATERSHEETS\r\n\
        \t*WATERSHEET Pond_A\r\n\
        *MINX -7.5 *MAXX 8 *MINY -3 *MAXY 9 *ZHEIGHT 2.25\r\n\
        *FRESNELBIAS 0.01 *FRESNELPOWER 5 *REFLECTIONAMOUNT .2 *UVSCALE .75\r\n\
        *REFLECTIONCOLOR 1 .8 .7 1 *WATERCOLOR1 0 .2 .4 .5 *WATERCOLOR2 0 .3 .6 .8\r\n\
        *NORMALMAP Textures\\Ripple.dds *ENVIRONMENTMAP Sky\\Cloud.dds\r\n\
        *END_SHEET *END_WATERSHEETS\r\n\
        *BEGIN_WATERSHEETDATA *WATERSHEETDATA *INDEX 004 *INDEX 8\r\n\
        *NORMALMAP Textures\\Other.dds *ENDWATERSHEETDATA *END_WATERSHEETDATA\0\0suffix";
    let catalog = water_dat::parse(input).unwrap();
    let records: Vec<_> = catalog.records().collect();
    let kinds: Vec<_> = records.iter().map(|record| record.kind).collect();
    assert!(matches!(
        kinds.as_slice(),
        [
            BeginSheets,
            BeginSheet(_),
            MinX(_),
            MaxX(_),
            MinY(_),
            MaxY(_),
            ZHeight(_),
            FresnelBias(_),
            FresnelPower(_),
            ReflectionAmount(_),
            UvScale(_),
            ReflectionColor(_),
            WaterColor1(_),
            WaterColor2(_),
            NormalMap(_),
            EnvironmentMap(_),
            EndSheet,
            EndSheets,
            BeginMaterials,
            BeginMaterial,
            Index(_),
            Index(_),
            NormalMap(_),
            EndMaterial,
            EndMaterials,
        ]
    ));
    let BeginSheet(name) = kinds[1] else {
        unreachable!()
    };
    assert_eq!(name.raw, b"Pond_A\r");
    assert_eq!(name.bytes, b"Pond_A");
    assert_eq!(&input[name.byte_offset..][..name.raw.len()], name.raw);
    let WaterColor1(channels) = kinds[12] else {
        unreachable!()
    };
    assert_eq!(
        channels.map(|token| token.bytes),
        [b"0".as_slice(), b".2", b".4", b".5"]
    );
    let Index(id) = kinds[20] else { unreachable!() };
    assert_eq!(id.bytes, b"004");
    let NormalMap(path) = kinds[22] else {
        unreachable!()
    };
    assert_eq!(path.bytes, br"Textures\Other.dds");
    for record in records {
        assert_eq!(
            &input[record.key.byte_offset..][..record.key.raw.len()],
            record.key.raw
        );
    }
    assert_eq!(catalog.source(), input);
    assert_eq!(
        catalog.nul_offset(),
        input.iter().position(|&byte| byte == 0)
    );
    assert_eq!(catalog.trailing_data(), Some(b"\0suffix".as_slice()));
    assert_eq!(catalog.records().count(), kinds.len());
}

#[test]
fn rejects_wrong_scope_arity_and_truncated_sections() {
    use ParseError::*;

    let input = b"*BEGIN_WATERSHEETS *WATERSHEET Lake *INDEX 1 *END_SHEET *END_WATERSHEETS";
    assert_eq!(
        water_dat::parse(input).unwrap_err(),
        UnexpectedDirective {
            offset: b"*BEGIN_WATERSHEETS *WATERSHEET Lake ".len()
        },
    );
    let input = b"*BEGIN_WATERSHEETDATA *WATERSHEETDATA *WATERCOLOR2 .1 .2 .3 *ENDWATERSHEETDATA *END_WATERSHEETDATA";
    assert_eq!(
        water_dat::parse(input).unwrap_err(),
        MissingValue {
            offset: b"*BEGIN_WATERSHEETDATA *WATERSHEETDATA ".len()
        },
    );
    let prefix = b"*BEGIN_WATERSHEETDATA *WATERSHEETDATA";
    let input = [
        prefix.as_slice(),
        b"\0 *ENDWATERSHEETDATA *END_WATERSHEETDATA",
    ]
    .concat();
    assert_eq!(
        water_dat::parse(&input).unwrap_err(),
        Unclosed {
            expected: "*ENDWATERSHEETDATA",
            offset: prefix.len()
        },
    );
    let input = b"*BEGIN_WATERSHEETS *WATERSHEET";
    assert_eq!(
        water_dat::parse(input).unwrap_err(),
        MissingValue {
            offset: b"*BEGIN_WATERSHEETS ".len()
        },
    );
    for input in [
        b"*begin_watersheets *END_WATERSHEETS".as_slice(),
        b"*BEGIN_WATERSHEETS *NORMALMAP InWrongScope.dds *END_WATERSHEETS",
        b"*BEGIN_WATERSHEETDATA *WATERSHEETDATA *ZHEIGHT 1 *ENDWATERSHEETDATA *END_WATERSHEETDATA",
        b"*BEGIN_WATERSHEETDATA *WATERSHEETDATA *END_WATERSHEETDATA",
        b"*BEGIN_WATERSHEETS *END_WATERSHEETS trailing",
    ] {
        assert!(matches!(
            water_dat::parse(input),
            Err(UnexpectedDirective { .. })
        ));
    }
}

#[test]
fn handles_independent_sections_and_limits_the_complete_input() {
    let input = b"*BEGIN_WATERSHEETS *END_WATERSHEETS";
    let catalog = water_dat::parse(input).unwrap();
    assert_eq!(catalog.nul_offset(), None);
    assert_eq!(catalog.trailing_data(), None);
    let input = b"*BEGIN_WATERSHEETDATA *END_WATERSHEETDATA \
        *BEGIN_WATERSHEETS *END_WATERSHEETS\0";
    let catalog = water_dat::parse_with_limit(input, input.len()).unwrap();
    assert_eq!(catalog.trailing_data(), Some(b"".as_slice()));
    assert_eq!(catalog.records().count(), 4);
    assert_eq!(
        water_dat::parse_with_limit(input, input.len() - 1).unwrap_err(),
        ParseError::ByteLimit {
            len: input.len(),
            limit: input.len() - 1
        },
    );
    assert_eq!(
        water_dat::parse(b" \t\0opaque").unwrap_err(),
        ParseError::Empty { offset: 2 },
    );
}
