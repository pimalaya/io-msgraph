//! # Contacts as vCard
//!
//! The projection of Graph contacts onto vCards and back.

mod folding;

use io_msgraph::v1::{
    field::MsgraphField,
    rest::users::{
        contacts::{
            MsgraphContact, MsgraphPhysicalAddress, MsgraphSingleValueExtendedProperty, vcard::*,
        },
        messages::MsgraphEmailAddress,
    },
};

use crate::folding::{folded, sample, unfolded};

/// A contact filling every field the projection manages.
fn full_contact() -> MsgraphContact {
    MsgraphContact {
        display_name: MsgraphField::Set("Jane Doe".into()),
        given_name: MsgraphField::Set("Jane".into()),
        middle_name: MsgraphField::Set("Q.".into()),
        surname: MsgraphField::Set("Doe".into()),
        title: MsgraphField::Set("Dr.".into()),
        generation: MsgraphField::Set("Jr.".into()),
        nick_name: MsgraphField::Set("Janie".into()),
        email_addresses: MsgraphField::Set(vec![MsgraphEmailAddress {
            name: None,
            address: Some("jane@doe.org".into()),
        }]),
        im_addresses: MsgraphField::Set(vec!["xmpp:jane@doe.org".into()]),
        business_phones: MsgraphField::Set(vec!["+331111".into()]),
        home_phones: MsgraphField::Set(vec!["+332222".into()]),
        mobile_phone: MsgraphField::Set("+333333".into()),
        home_address: MsgraphField::Set(MsgraphPhysicalAddress {
            street: Some("12 Main St".into()),
            city: Some("Paris".into()),
            state: Some("IDF".into()),
            country_or_region: Some("France".into()),
            postal_code: Some("75000".into()),
        }),
        business_address: MsgraphField::Set(MsgraphPhysicalAddress {
            street: Some("1 Work Way".into()),
            city: Some("Lyon".into()),
            state: None,
            country_or_region: None,
            postal_code: None,
        }),
        other_address: MsgraphField::Set(MsgraphPhysicalAddress {
            street: Some("3 Other Rd".into()),
            city: None,
            state: None,
            country_or_region: None,
            postal_code: None,
        }),
        company_name: MsgraphField::Set("ACME".into()),
        department: MsgraphField::Set("R&D".into()),
        job_title: MsgraphField::Set("Boss".into()),
        profession: MsgraphField::Set("Engineer".into()),
        business_home_page: MsgraphField::Set("https://doe.org".into()),
        birthday: MsgraphField::Set("1983-04-01T00:00:00Z".into()),
        spouse_name: MsgraphField::Set("John Doe".into()),
        children: MsgraphField::Set(vec!["Jimmy".into()]),
        personal_notes: MsgraphField::Set("a note".into()),
        categories: MsgraphField::Set(vec!["friends".into(), "band".into()]),
        ..Default::default()
    }
}

#[test]
fn to_vcard_projects_every_mapped_field() {
    let mut contact = full_contact();
    contact.id = "AAMkAGI2".into();

    let vcard = (contact).to_vcard();
    assert!(vcard.contains("VERSION:4.0\r\n"));
    assert!(vcard.contains("UID:AAMkAGI2\r\n"));
    assert!(vcard.contains("FN:Jane Doe\r\n"));
    assert!(vcard.contains("N:Doe;Jane;Q.;Dr.;Jr.\r\n"));
    assert!(vcard.contains("NICKNAME:Janie\r\n"));
    assert!(vcard.contains("EMAIL:jane@doe.org\r\n"));
    assert!(vcard.contains("IMPP:xmpp:jane@doe.org\r\n"));
    assert!(vcard.contains("TEL;TYPE=work:+331111\r\n"));
    assert!(vcard.contains("TEL;TYPE=home:+332222\r\n"));
    assert!(vcard.contains("TEL;TYPE=cell:+333333\r\n"));
    assert!(vcard.contains("ADR;TYPE=home:;;12 Main St;Paris;IDF;75000;France\r\n"));
    assert!(vcard.contains("ADR;TYPE=work:;;1 Work Way;Lyon;;;\r\n"));
    assert!(vcard.contains("ADR:;;3 Other Rd;;;;\r\n"));
    assert!(vcard.contains("ORG:ACME;R&D\r\n"));
    assert!(vcard.contains("TITLE:Boss\r\n"));
    assert!(vcard.contains("ROLE:Engineer\r\n"));
    assert!(vcard.contains("URL:https://doe.org\r\n"));
    assert!(vcard.contains("BDAY:1983-04-01\r\n"));
    assert!(vcard.contains("NOTE:a note\r\n"));
    assert!(vcard.contains("CATEGORIES:friends,band\r\n"));
    assert!(vcard.contains("RELATED;TYPE=spouse;VALUE=text:John Doe\r\n"));
    assert!(vcard.contains("RELATED;TYPE=child;VALUE=text:Jimmy\r\n"));
}

#[test]
fn to_vcard_composes_fn_from_name_parts() {
    let contact = MsgraphContact {
        given_name: MsgraphField::Set("Jane".into()),
        surname: MsgraphField::Set("Doe".into()),
        ..Default::default()
    };
    assert!((contact).to_vcard().contains("FN:Jane Doe\r\n"));
}

#[test]
fn from_vcard_reads_managed_props() {
    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nUID:abc\r\nFN:Jane Doe\r\n\
        N:Doe;Jane;Q.;Dr.;\r\nNICKNAME:Janie,JJ\r\nEMAIL:jane@doe.org\r\n\
        IMPP:xmpp:jane@doe.org\r\nTEL;TYPE=cell:+333333\r\n\
        TEL;TYPE=home,voice:+332222\r\nTEL:+331111\r\n\
        ADR;TYPE=home:;;12 Main St;Paris;IDF;75000;France\r\nORG:ACME;R&D\r\n\
        TITLE:Boss\r\nROLE:Engineer\r\nURL:https://doe.org\r\nBDAY:1983-04-01\r\n\
        NOTE:a note\r\nCATEGORIES:friends,band\r\n\
        RELATED;TYPE=spouse;VALUE=text:John Doe\r\n\
        RELATED;TYPE=child;VALUE=text:Jimmy\r\nEND:VCARD\r\n";

    let contact = MsgraphContact::from_vcard(vcard).unwrap();
    assert_eq!(contact.id, "");
    assert_eq!(contact.display_name.as_deref(), Some("Jane Doe"));
    assert_eq!(contact.surname.as_deref(), Some("Doe"));
    assert_eq!(contact.given_name.as_deref(), Some("Jane"));
    assert_eq!(contact.middle_name.as_deref(), Some("Q."));
    assert_eq!(contact.title.as_deref(), Some("Dr."));
    assert_eq!(contact.nick_name.as_deref(), Some("Janie"));
    let emails = contact.email_addresses.as_option().unwrap();
    assert_eq!(emails[0].address.as_deref(), Some("jane@doe.org"));
    assert_eq!(
        contact.im_addresses.as_option().unwrap(),
        &vec!["xmpp:jane@doe.org".to_string()]
    );
    assert_eq!(contact.mobile_phone.as_deref(), Some("+333333"));
    assert_eq!(
        contact.home_phones.as_option().unwrap(),
        &vec!["+332222".to_string()]
    );
    assert_eq!(
        contact.business_phones.as_option().unwrap(),
        &vec!["+331111".to_string()]
    );
    let home = contact.home_address.as_option().unwrap();
    assert_eq!(home.street.as_deref(), Some("12 Main St"));
    assert_eq!(home.city.as_deref(), Some("Paris"));
    assert_eq!(home.state.as_deref(), Some("IDF"));
    assert_eq!(home.postal_code.as_deref(), Some("75000"));
    assert_eq!(home.country_or_region.as_deref(), Some("France"));
    assert_eq!(contact.company_name.as_deref(), Some("ACME"));
    assert_eq!(contact.department.as_deref(), Some("R&D"));
    assert_eq!(contact.job_title.as_deref(), Some("Boss"));
    assert_eq!(contact.profession.as_deref(), Some("Engineer"));
    assert_eq!(
        contact.business_home_page.as_deref(),
        Some("https://doe.org")
    );
    assert_eq!(contact.birthday.as_deref(), Some("1983-04-01T00:00:00Z"));
    assert_eq!(contact.spouse_name.as_deref(), Some("John Doe"));
    assert_eq!(
        contact.children.as_option().unwrap(),
        &vec!["Jimmy".to_string()]
    );
    assert_eq!(contact.personal_notes.as_deref(), Some("a note"));
    assert_eq!(
        contact.categories.as_option().unwrap(),
        &vec!["friends".to_string(), "band".to_string()]
    );
}

#[test]
fn from_vcard_clears_absent_managed_fields_and_keeps_unmanaged_unset() {
    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nEND:VCARD\r\n";
    let contact = MsgraphContact::from_vcard(vcard).unwrap();

    assert_eq!(contact.spouse_name, MsgraphField::Null);
    assert_eq!(contact.mobile_phone, MsgraphField::Null);
    assert_eq!(contact.home_address, MsgraphField::Null);
    assert_eq!(contact.business_phones, MsgraphField::Set(vec![]));
    assert_eq!(contact.email_addresses, MsgraphField::Set(vec![]));

    assert_eq!(contact.file_as, MsgraphField::Unset);
    assert_eq!(contact.assistant_name, MsgraphField::Unset);
    assert_eq!(contact.manager, MsgraphField::Unset);
    assert_eq!(contact.office_location, MsgraphField::Unset);
}

#[test]
fn update_from_vcard_keeps_only_changed_fields() {
    let base = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane Doe\r\n\
        TEL;TYPE=cell:+333333\r\nEMAIL:jane@doe.org\r\n\
        NOTE:a note\r\nEND:VCARD\r\n";
    let edited = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane Doe\r\n\
        TEL;TYPE=cell:+444444\r\nEMAIL:jane@doe.org\r\nEND:VCARD\r\n";

    let contact = MsgraphContact::update_from_vcard(edited, base).unwrap();

    assert_eq!(contact.mobile_phone.as_deref(), Some("+444444"));
    assert_eq!(contact.personal_notes, MsgraphField::Null);

    // NOTE: unchanged on both sides means out of the body, since a
    // gratuitous null is what the Outlook backend chokes on.
    assert_eq!(contact.display_name, MsgraphField::Unset);
    assert_eq!(contact.email_addresses, MsgraphField::Unset);
    assert_eq!(contact.birthday, MsgraphField::Unset);
    assert_eq!(contact.home_address, MsgraphField::Unset);
    assert_eq!(contact.categories, MsgraphField::Unset);
}

/// Graph recomposes `displayName` from the name parts when a PATCH
/// changes one of them or `companyName` without naming it (live,
/// 2026-11-24), so such a patch carries the card's display name.
#[test]
fn update_from_vcard_of_a_name_part_keeps_the_display_name() {
    let base = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane the Pilot\r\n\
        N:Doe;Jane;;;\r\nTITLE:T1\r\nEND:VCARD\r\n";

    for edited in [
        "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane the Pilot\r\n\
        N:Doe;Jane;;;\r\nTITLE:T1\r\nORG:Acme\r\nEND:VCARD\r\n",
        "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane the Pilot\r\n\
        N:Roe;Jane;;;\r\nTITLE:T1\r\nEND:VCARD\r\n",
        "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane the Pilot\r\n\
        N:Doe;Janet;;;\r\nTITLE:T1\r\nEND:VCARD\r\n",
    ] {
        let contact = MsgraphContact::update_from_vcard(edited, base).unwrap();
        assert_eq!(
            contact.display_name,
            MsgraphField::Set("Jane the Pilot".to_string()),
            "{edited}"
        );
    }

    let edited = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Jane the Pilot\r\n\
        N:Doe;Jane;;;\r\nTITLE:T2\r\nEND:VCARD\r\n";
    let contact = MsgraphContact::update_from_vcard(edited, base).unwrap();
    assert_eq!(contact.display_name, MsgraphField::Unset);
}

#[test]
fn update_from_vcard_clears_collections_with_empty_sets() {
    let base = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\n\
        TEL;TYPE=home:+332222\r\nCATEGORIES:friends\r\nEND:VCARD\r\n";
    let edited = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nEND:VCARD\r\n";

    let contact = MsgraphContact::update_from_vcard(edited, base).unwrap();
    assert_eq!(contact.home_phones, MsgraphField::Set(vec![]));
    assert_eq!(contact.categories, MsgraphField::Set(vec![]));
}

#[test]
fn update_from_vcard_of_identical_cards_is_empty() {
    let vcard = (full_contact()).to_vcard();
    let contact = MsgraphContact::update_from_vcard(&vcard, &vcard).unwrap();
    assert_eq!(contact, MsgraphContact::default());
}

#[test]
fn create_from_vcard_drops_nulls_and_empty_collections() {
    let vcard = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:X\r\nTEL;TYPE=CELL:+331111\r\nEND:VCARD\r\n";
    let contact = MsgraphContact::create_from_vcard(vcard).unwrap();

    assert_eq!(contact.display_name.as_deref(), Some("X"));
    assert_eq!(contact.mobile_phone.as_deref(), Some("+331111"));
    assert_eq!(contact.spouse_name, MsgraphField::Unset);
    assert_eq!(contact.home_address, MsgraphField::Unset);
    assert_eq!(contact.business_phones, MsgraphField::Unset);
    assert_eq!(contact.email_addresses, MsgraphField::Unset);
}

#[test]
fn from_vcard_respects_graph_slots() {
    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\n\
        TEL;TYPE=cell:+331111\r\nTEL;TYPE=cell:+332222\r\n\
        TEL;TYPE=work:+333331\r\nTEL;TYPE=work:+333332\r\nTEL:+333333\r\n\
        TEL;TYPE=home:+334441\r\nTEL;TYPE=home:+334442\r\nTEL;TYPE=home:+334443\r\n\
        ADR;TYPE=home:;;First St;;;;\r\nADR;TYPE=home:;;Second St;;;;\r\n\
        EMAIL:a@x.org\r\nEMAIL:b@x.org\r\nEMAIL:c@x.org\r\nEMAIL:d@x.org\r\n\
        IMPP:xmpp:a@x.org\r\nIMPP:xmpp:b@x.org\r\nIMPP:xmpp:c@x.org\r\nIMPP:xmpp:d@x.org\r\n\
        RELATED;TYPE=spouse:urn:uuid:03a0e51f\r\nEND:VCARD\r\n";

    let contact = MsgraphContact::from_vcard(vcard).unwrap();

    // NOTE: one mobile slot, so the second cell TEL is dropped
    // rather than misfiled as a business phone.
    assert_eq!(contact.mobile_phone.as_deref(), Some("+331111"));

    assert_eq!(
        contact.business_phones.as_option().unwrap(),
        &vec!["+333331".to_string(), "+333332".to_string()]
    );
    assert_eq!(
        contact.home_phones.as_option().unwrap(),
        &vec!["+334441".to_string(), "+334442".to_string()]
    );
    assert_eq!(contact.email_addresses.as_option().unwrap().len(), 3);
    assert_eq!(contact.im_addresses.as_option().unwrap().len(), 3);

    let home = contact.home_address.as_option().unwrap();
    assert_eq!(home.street.as_deref(), Some("First St"));
    assert_eq!(contact.spouse_name, MsgraphField::Null);
}

#[test]
fn round_trip() {
    let contact = full_contact();

    // NOTE: the full-state projection always carries the (empty)
    // stash slot, so a cleared stash is distinguishable from an
    // unchanged one.
    let mut expected = contact.clone();
    expected.single_value_extended_properties =
        MsgraphField::Set(vec![MsgraphSingleValueExtendedProperty {
            id: MSGRAPH_CONTACT_STASH_ID.to_string(),
            value: String::new(),
        }]);

    assert_eq!(
        MsgraphContact::from_vcard(&contact.to_vcard()).unwrap(),
        expected
    );
}

#[test]
fn stash_preserves_unprojected_props() {
    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nX-FOO;TYPE=bar:baz\r\n\
        EMAIL:a@x.org\r\nEMAIL:b@x.org\r\nEMAIL:c@x.org\r\nEMAIL:d@x.org\r\nEND:VCARD\r\n";

    let contact = MsgraphContact::from_vcard(vcard).unwrap();
    let props = contact
        .single_value_extended_properties
        .as_option()
        .unwrap();
    assert_eq!(props[0].id, MSGRAPH_CONTACT_STASH_ID);
    assert_eq!(props[0].value, "X-FOO;TYPE=bar:baz\nEMAIL:d@x.org");

    let restored = (contact).to_vcard();
    assert!(restored.contains("X-FOO;TYPE=bar:baz\r\n"));
    assert!(restored.contains("EMAIL:d@x.org\r\n"));
    assert!(restored.ends_with("END:VCARD\r\n"));
}

#[test]
fn minted_props_project_and_consume() {
    let mut contact = full_contact();
    contact.file_as = MsgraphField::Set("Doe, Jane".into());
    contact.office_location = MsgraphField::Set("B2".into());
    contact.assistant_name = MsgraphField::Set("Sam".into());
    contact.manager = MsgraphField::Set("Alex".into());

    let vcard = (contact).to_vcard();
    assert!(vcard.contains("X-MSGRAPH-FILE-AS:Doe\\, Jane\r\n"));
    assert!(vcard.contains("X-MSGRAPH-OFFICE-LOCATION:B2\r\n"));
    assert!(vcard.contains("X-MSGRAPH-ASSISTANT:Sam\r\n"));
    assert!(vcard.contains("X-MSGRAPH-MANAGER:Alex\r\n"));

    // NOTE: consumed on the way back, so the fields stay Unset and
    // the lines stay out of the stash.
    let back = MsgraphContact::from_vcard(&vcard).unwrap();
    assert_eq!(back.file_as, MsgraphField::Unset);
    assert_eq!(back.office_location, MsgraphField::Unset);
    assert_eq!(back.assistant_name, MsgraphField::Unset);
    assert_eq!(back.manager, MsgraphField::Unset);
    let props = back.single_value_extended_properties.as_option().unwrap();
    assert_eq!(props[0].value, "");
}

#[test]
fn update_from_vcard_tracks_the_stash() {
    let base = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nX-FOO:bar\r\nEND:VCARD\r\n";
    let unchanged = MsgraphContact::update_from_vcard(base, base).unwrap();
    assert_eq!(
        unchanged.single_value_extended_properties,
        MsgraphField::Unset
    );

    let cleared = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nEND:VCARD\r\n";
    let delta = MsgraphContact::update_from_vcard(cleared, base).unwrap();
    let props = delta.single_value_extended_properties.as_option().unwrap();
    assert_eq!(props[0].value, "");
}

#[test]
fn create_from_vcard_drops_the_empty_stash() {
    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nEND:VCARD\r\n";
    let contact = MsgraphContact::create_from_vcard(vcard).unwrap();
    assert_eq!(
        contact.single_value_extended_properties,
        MsgraphField::Unset
    );

    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nX-FOO:bar\r\nEND:VCARD\r\n";
    let contact = MsgraphContact::create_from_vcard(vcard).unwrap();
    let props = contact
        .single_value_extended_properties
        .as_option()
        .unwrap();
    assert_eq!(props[0].value, "X-FOO:bar");
}

#[test]
fn the_expand_clause_names_the_stash() {
    let quoted = format!("'{MSGRAPH_CONTACT_STASH_ID}'");
    assert!(MSGRAPH_CONTACT_STASH_EXPAND.contains(&quoted));
}

#[test]
fn a_vcard_uid_rides_the_stash_and_wins_over_the_graph_id() {
    let vcard = "BEGIN:VCARD\r\nVERSION:4.0\r\nUID:urn:uuid:4fbe8971\r\n\
        FN:Jane Doe\r\nEND:VCARD\r\n";

    let mut contact = MsgraphContact::create_from_vcard(vcard).unwrap();
    // NOTE: what Graph hands back after the create: its own id, and the
    // stash it was given.
    contact.id = "AAMkAGI2".into();

    assert_eq!(contact.stashed_uid().as_deref(), Some("urn:uuid:4fbe8971"));
    let vcard = contact.to_vcard();
    assert!(vcard.contains("UID:urn:uuid:4fbe8971\r\n"));
    assert!(!vcard.contains("UID:AAMkAGI2"));
}

/// A card holding `extra`, its lines ended by `eol`.
fn stashing(extra: &str, eol: &str) -> String {
    ["BEGIN:VCARD", "VERSION:4.0", "FN:X", extra, "END:VCARD", ""].join(eol)
}

#[test]
fn a_folded_uid_reads_back_whole() {
    let uid = "040000008200E00074C5B7101A82".repeat(4);
    let line = format!("UID:{uid}");
    let card = stashing(&folded(&line, 75, "\r\n"), "\r\n");

    let contact = MsgraphContact::from_vcard(&card).unwrap();

    assert_eq!(contact.stashed_uid().as_deref(), Some(uid.as_str()));
    assert!(unfolded(&contact.to_vcard()).contains(&line));
}

#[test]
fn a_stash_stored_folded_reads_back_whole() {
    let lines = [
        format!("UID:{}", "040000008200E00074C5B7101A82".repeat(4)),
        format!("X-CUSTOM:{}", sample(200)),
        String::from("X-LAST:1"),
    ];
    // NOTE: the stash once held each line as its writer folded it.
    let value = lines.each_ref().map(|line| folded(line, 75, "\r\n"));
    let contact = MsgraphContact {
        single_value_extended_properties: MsgraphField::Set(vec![
            MsgraphSingleValueExtendedProperty {
                id: MSGRAPH_CONTACT_STASH_ID.into(),
                value: value.join("\n"),
            },
        ]),
        ..full_contact()
    };

    assert_eq!(contact.stashed_uid().as_deref(), Some(&lines[0][4..]));

    let back = unfolded(&contact.to_vcard());
    for line in &lines {
        assert!(back.contains(line), "{back:?}");
    }
}

#[test]
fn a_uid_holding_separators_is_answered_whole() {
    let card = stashing("UID:urn:x:a,b;c", "\r\n");

    let contact = MsgraphContact::create_from_vcard(&card).unwrap();

    assert_eq!(contact.stashed_uid().as_deref(), Some("urn:x:a,b;c"));
    assert!(contact.to_vcard().contains("UID:urn:x:a,b;c\r\n"));
}

#[test]
fn a_name_suffix_rides_the_generation() {
    let card = stashing("N:King;Martin;Luther;Dr.;Jr.", "\r\n");

    let contact = MsgraphContact::from_vcard(&card).unwrap();
    assert_eq!(contact.generation, MsgraphField::Set("Jr.".into()));
    assert_eq!(serde_json::to_value(&contact).unwrap()["generation"], "Jr.");
    assert!(
        contact
            .to_vcard()
            .contains("N:King;Martin;Luther;Dr.;Jr.\r\n")
    );

    let plain = stashing("N:King;Martin;Luther;Dr.;", "\r\n");
    let contact = MsgraphContact::from_vcard(&plain).unwrap();
    assert_eq!(contact.generation, MsgraphField::Null);

    let patch = MsgraphContact::update_from_vcard(&plain, &card).unwrap();
    assert_eq!(
        serde_json::to_value(&patch).unwrap(),
        serde_json::json!({"displayName": "X", "generation": null})
    );
}

#[test]
fn a_contact_graph_created_mints_its_uid_from_the_graph_id() {
    let contact = MsgraphContact {
        id: "AAMkAGI2".into(),
        display_name: MsgraphField::Set("Jane Doe".into()),
        ..Default::default()
    };

    assert_eq!(contact.stashed_uid(), None);
    assert!(contact.to_vcard().contains("UID:AAMkAGI2\r\n"));
}
