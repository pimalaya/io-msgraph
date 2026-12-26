//! # To Do lists
//!
//! Microsoft To Do task lists (`users.todo.lists`): list, get, create,
//! update, delete and delta.
//!
//! <https://learn.microsoft.com/en-us/graph/api/resources/todotasklist>

use alloc::string::String;

use serde::{Deserialize, Serialize};

use crate::v1::field::MsgraphField;

#[cfg(feature = "client")]
pub mod create;
#[cfg(feature = "client")]
pub mod delete;
#[cfg(feature = "client")]
pub mod delta;
#[cfg(feature = "client")]
pub mod get;
#[cfg(feature = "client")]
pub mod list;
#[cfg(feature = "client")]
pub mod update;

/// A To Do task list of the user (Graph's `todoTaskList`). Doubles as
/// the create/update body.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MsgraphTodoList {
    /// The version of the list, changing with every edit, read-only.
    #[serde(
        default,
        rename = "@odata.etag",
        skip_serializing_if = "Option::is_none"
    )]
    pub etag: Option<String>,
    /// The unique identifier of the list.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The list name.
    #[serde(default, skip_serializing_if = "MsgraphField::is_unset")]
    pub display_name: MsgraphField<String>,
    /// Whether the user owns the list, read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_owner: Option<bool>,
    /// Whether the list is shared with other users, read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_shared: Option<bool>,
    /// Which built-in list this is, if any, read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wellknown_list_name: Option<MsgraphTodoWellknownListName>,
}

/// The built-in list a To Do list is, which cannot be renamed or
/// deleted.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum MsgraphTodoWellknownListName {
    /// A list the user created.
    None,
    /// The built-in Tasks list.
    DefaultList,
    /// The built-in Flagged email list, holding the tasks of flagged
    /// messages.
    FlaggedEmails,
    /// A built-in list this version does not know.
    #[serde(other)]
    UnknownFutureValue,
}

#[cfg(all(test, feature = "client"))]
mod tests {
    use crate::v1::{page::MsgraphPage, rest::users::todo::lists::*};

    /// A well-known name this version does not know reads as
    /// `UnknownFutureValue`.
    #[test]
    fn todo_list_list_reads_the_built_in_lists() {
        let body = r#"{
            "value": [
                { "@odata.etag": "W/\"vpgg2g==\"", "displayName": "Tasks", "isOwner": true,
                  "isShared": false, "wellknownListName": "defaultList", "id": "TL1" },
                { "displayName": "Later", "wellknownListName": "somethingNew", "id": "TL2" }
            ]
        }"#;

        let out: MsgraphPage<MsgraphTodoList> = serde_json::from_str(body).unwrap();

        assert_eq!(out.value[0].etag.as_deref(), Some("W/\"vpgg2g==\""));
        assert_eq!(
            out.value[0].wellknown_list_name,
            Some(MsgraphTodoWellknownListName::DefaultList)
        );
        assert_eq!(
            out.value[1].wellknown_list_name,
            Some(MsgraphTodoWellknownListName::UnknownFutureValue)
        );
    }
}
