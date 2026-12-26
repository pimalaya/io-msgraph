//! # Calendars
//!
//! The calendar half of the binding: the calendars of the mailbox, the
//! events of one as iCalendars through io-msgraph's `ical` projection.
//!
//! An item is a lone event or a series, under the id Graph gives the event
//! or the master of the series. A series is one iCalendar: its master read
//! by id, the only read telling its cancelled occurrences, and its
//! exceptions, read from its instances. It is written as its master, then
//! each occurrence cancelled or overridden through the instance Graph lists
//! for it. What Graph cannot hold is left out and noted
//! ([`PimNote::LeftOut`]). Graph holds events alone: a listing of another
//! kind is empty, a write of one refused.
//!
//! Graph narrows a listing by time through its calendar view alone, which
//! expands every series, so a listing reads the events of the calendar
//! whole. The exceptions of a series are read within the window listed,
//! else [`HORIZON_YEARS`] either side of today, which the clock of the host
//! tells.
//!
//! Graph addresses an event by its id alone, whatever its calendar: each
//! read, update and deletion first reads the event, then asks the calendar
//! whether it holds it. It takes no `If-Match` either: a gate is compared with the
//! `changeKey` read just before the write, a write landing in between not
//! caught. It mails the attendees as it decides, the `send_updates` of a
//! write not being read.

use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};

use chrono::{DateTime, Utc};
use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::Http;
use io_net::NetIo;
use io_pim::{
    calendar::{
        PimCalendarCreate, PimCalendarDelete, PimCalendarList, PimCalendarUpdate, PimComponentKind,
        PimEventAdd, PimEventAddParams, PimEventDelete, PimEventDeleteParams, PimEventGet,
        PimEventList, PimEventListParams, PimEventScope, PimEventSearch, PimEventUpdate,
        PimEventUpdateParams, PimEventWindow,
    },
    capability::{
        PimCapability as C,
        PimSupport::{self, Full, None as Not, Partial},
    },
    collection::{
        PimCollection, PimCollectionCreateParams, PimCollectionCreated, PimCollectionDeleteParams,
        PimCollectionDeleted, PimCollectionListParams, PimCollectionUpdateParams,
        PimCollectionUpdated, PimCollections, PimItem, PimItemAdded, PimItemDeleteParams,
        PimItemDeleted, PimItemGetParams, PimItemRead, PimItemUpdateParams, PimItemUpdated,
        PimItems, PimNote,
    },
    error::{PimError, PimErrorCode, Result},
};
use io_time::{TimeAsk, TimeWall};
use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use secrecy::SecretString;

use crate::{
    pim::{self, CHANGE_KEY, MsgraphPimConfig, backend, is_missing},
    v1::{
        client::MsgraphSession,
        field::MsgraphField,
        page::msgraph_page_get,
        rest::users::{
            calendars::{
                MsgraphCalendar,
                create::msgraph_calendar_create,
                delete::msgraph_calendar_delete,
                list::{MsgraphCalendarListParams, msgraph_calendar_list},
                update::msgraph_calendar_update,
            },
            events::{
                MsgraphEvent, MsgraphEventType,
                create::msgraph_event_create,
                delete::msgraph_event_delete,
                get::msgraph_event_get,
                ical::{
                    MSGRAPH_EVENT_ICAL_SELECT, MSGRAPH_EVENT_STASH_EXPAND, MsgraphEventIcalError,
                    MsgraphEventInstanceAction, MsgraphEventInstanceChange, MsgraphEventSeries,
                },
                instances::msgraph_event_instance_list,
                list::{MsgraphEventListParams, msgraph_event_list, msgraph_event_list_from_link},
                update::msgraph_event_update,
            },
        },
        send::MsgraphSendError,
    },
};

/// What a write of an event leaves out.
const EVENTS: &str = "events only; RDATE, EXRULE and RANGE are left out";

/// The rows of the calendar capabilities.
pub(crate) const CAPABILITIES: &[(C, PimSupport)] = &[
    (C::CalendarList, Full),
    (C::CalendarCreate, Full),
    (
        C::CalendarCreateId,
        Not("the server mints the id of a calendar"),
    ),
    (C::CalendarUpdate, Full),
    (
        C::CalendarDelete,
        Partial("the default calendar cannot be deleted"),
    ),
    (
        C::CalendarUpdateDescription,
        Not("a Graph calendar carries no description"),
    ),
    (
        C::CalendarUpdateColor,
        Not("its colour is one of a palette, never an RGB one"),
    ),
    (C::EventList, Full),
    (C::EventRead, Full),
    (C::EventAdd, Partial(EVENTS)),
    (C::EventUpdate, Partial(EVENTS)),
    (C::EventDelete, Full),
    (C::EventUpdateIfMatch, Partial(CHANGE_KEY)),
    (C::EventDeleteIfMatch, Partial(CHANGE_KEY)),
    (
        C::EventAddOnlineMeeting,
        Not("the sync engine of a pimdir store creates it"),
    ),
    (
        C::EventUpdateSendUpdates,
        Not("Graph notifies the attendees as it decides"),
    ),
];

/// The calendars a listing page asks for.
const CALENDARS_TOP: u32 = 100;

/// The events a listing page asks for.
const EVENTS_TOP: u32 = 500;

/// How far either side of today a series is read for exceptions when no
/// window is listed.
const HORIZON_YEARS: i16 = 5;

/// The refusal of a description or a colour.
const NAME_ALONE: &str = "Microsoft Graph calendars carry neither a description nor an RGB colour";

impl MsgraphPimConfig {
    /// The code a failed request gives a calendar capability, read without
    /// taking the error: as [`error_code`](Self::error_code), and two
    /// refusals more, `calendar-duplicate` for the name of a calendar held
    /// already (`ErrorFolderExists`) and `precondition-failed` for a version
    /// that moved (412).
    pub fn calendar_error_code(err: &MsgraphSendError) -> PimErrorCode {
        let code = err.api().and_then(|api| match (api.status, &*api.code) {
            (507, _) | (_, "ErrorQuotaExceeded") => None,
            (_, "ErrorFolderExists") => Some(PimErrorCode::CalendarDuplicate),
            (412, _) => Some(PimErrorCode::PreconditionFailed),
            _ => None,
        });

        code.unwrap_or_else(|| Self::error_code(err))
    }
}

impl<V: NetIo> PimCalendarList<V> for MsgraphPimConfig {
    /// Every calendar, in the order of Graph, which tells the default one.
    async fn calendar_list(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        _params: &PimCollectionListParams,
    ) -> Result<PimCollections> {
        let list = async |http, auth: &_, user: &_| calendars(http, auth, user).await;
        let collections = session.run(io, list).await?;
        Ok(PimCollections { collections })
    }
}

impl<V: NetIo> PimCalendarCreate<V> for MsgraphPimConfig {
    /// Creates the calendar, Graph giving its id whatever the one asked. A
    /// description or a colour is refused, no request sent; a namesake is a
    /// duplicate, Exchange keeping one calendar per name.
    async fn calendar_create(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimCollectionCreateParams<'_>,
    ) -> Result<PimCollectionCreated> {
        if params.description.is_some() || params.color.is_some() {
            return Err(backend(NAME_ALONE));
        }

        let calendar = named(params.name);
        let create = async |http, auth: &_, user: &_| {
            msgraph_calendar_create(http, auth, user, &calendar).await
        };
        let created = session.run(io, create).await;
        let created = created.map_err(|err| create_error(params.name, err))?;

        Ok(PimCollectionCreated {
            id: created.response.id,
            ..Default::default()
        })
    }
}

impl<V: NetIo> PimCalendarUpdate<V> for MsgraphPimConfig {
    /// Renames the calendar, nothing sent without a name. A description or
    /// a colour, written or cleared, is refused, no request sent.
    async fn calendar_update(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimCollectionUpdateParams<'_>,
    ) -> Result<PimCollectionUpdated> {
        if params.description.is_some() || params.color.is_some() {
            return Err(backend(NAME_ALONE));
        }

        let Some(name) = params.name else {
            return Ok(PimCollectionUpdated);
        };

        let calendar = named(name);
        let update = async |http, auth: &_, user: &_| {
            msgraph_calendar_update(http, auth, user, params.id, &calendar).await
        };
        session.run(io, update).await.map_err(failed)?;
        Ok(PimCollectionUpdated)
    }
}

impl<V: NetIo> PimCalendarDelete<V> for MsgraphPimConfig {
    /// Deletes the calendar and the events it holds, Graph refusing to
    /// delete the default one.
    async fn calendar_delete(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimCollectionDeleteParams<'_>,
    ) -> Result<PimCollectionDeleted> {
        let delete = async |http, auth: &_, user: &_| {
            msgraph_calendar_delete(http, auth, user, params.id).await
        };
        session.run(io, delete).await.map_err(failed)?;
        Ok(PimCollectionDeleted)
    }
}

impl<V: NetIo + Yields<TimeWall>> PimEventList<V> for MsgraphPimConfig {
    /// Reads every event of the calendar, then each series again. Another
    /// kind lists nothing and sends no request.
    ///
    /// A page is cut before a series is read again, so that it reads its
    /// own alone, and one place past it, to tell whether another follows. A
    /// series that could not be read holds its place, one gone since the
    /// listing leaves its place empty. The errors of a listing without a
    /// `take` come with its first page alone.
    ///
    /// Of a window, a series ending before it or starting after it is
    /// neither read again nor listed, a calendar keeping every series it
    /// ever had; any other event is listed, its times not being compared.
    /// The items of a `UID` are every one.
    async fn event_list(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimEventListParams<'_>,
    ) -> Result<PimItems> {
        let calendar = params.calendar;

        if params
            .kind
            .is_some_and(|kind| kind != PimComponentKind::Event)
        {
            return Ok(PimItems::default());
        }

        let (skip, take, window) = match params.scope {
            PimEventScope::Page { skip, take } => (skip, take, PimEventWindow::default()),
            PimEventScope::Window(window) => (0, None, window),
            PimEventScope::Uid(_) => (0, None, PimEventWindow::default()),
        };
        let days = window_days(&window)?;
        let within = read_within(days, today(io).await?)?;

        let list = async |http, auth: &_, user: &_| {
            let mut listed = events(http, auth, user, calendar).await?;
            if let Some(take) = take {
                let page = listed.into_iter().skip(skip).take(take.saturating_add(1));
                listed = page.collect();
            }
            let past = take.and_then(|take| listed.get(take));
            let past = past.map(|event| event.id.clone());
            let mut page = PimItems::default();

            for event in listed {
                if !reaches(&event, days) {
                    continue;
                }

                let id = event.id.clone();
                match reread(http, auth, user, event, within, &mut page.notes).await {
                    Ok((event, exceptions)) => {
                        page.items.push(item(calendar, &event, &exceptions));
                    }
                    Err(err) if is_event_missing(&err) => {}
                    Err(err) => {
                        let err = unreadable(&id, err);
                        page.errors.push((Some(id), err));
                    }
                }
            }

            if take.is_none() && skip > 0 {
                page.items = page.items.into_iter().skip(skip).collect();
                page.errors.clear();
            }

            if past.is_some() {
                page.items.retain(|item| Some(&item.id) != past.as_ref());
                page.errors.retain(|(id, _)| *id != past);
                page.more = true;
            }

            Ok(page)
        };

        session.run(io, list).await
    }
}

impl<V: NetIo + Yields<TimeWall>> PimEventGet<V> for MsgraphPimConfig {
    /// Reads the event, which the calendar must hold, then its exceptions
    /// when it is a series.
    async fn event_get(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimItemGetParams<'_>,
    ) -> Result<PimItemRead> {
        let PimItemGetParams { collection, id } = *params;
        let within = read_within((None, None), today(io).await?)?;
        let get = async |http, auth: &_, user: &_| {
            let event = held(http, auth, user, (collection, id))
                .await
                .map_err(|err| read_error((collection, id), err))?;
            let mut notes = Vec::new();
            let exceptions = exceptions(http, auth, user, &event, within, &mut notes).await?;

            Ok(PimItemRead {
                item: item(collection, &event, &exceptions),
                notes,
            })
        };

        session.run(io, get).await
    }
}

impl<V: NetIo> PimEventAdd<V> for MsgraphPimConfig {
    /// Creates the event, its `UID` kept beside the one Graph mints, then
    /// changes the occurrences of a series it cancels or overrides, noting
    /// the lines left out. The name is not read, Graph naming the event.
    ///
    /// An occurrence refused deletes the series again; a series that could
    /// not be is noted by the failure ([`PimNote::SeriesLeft`]).
    async fn event_add(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimEventAddParams<'_>,
    ) -> Result<PimItemAdded> {
        let calendar = params.item.collection;
        let series = MsgraphEventSeries::create_from_ical(params.item.contents);
        let series = series.map_err(invalid)?;
        let mut notes = left_out(&series);
        let add = async |http, auth: &_, user: &_| {
            create(http, auth, user, calendar, &series, &mut notes).await
        };

        match session.run(io, add).await {
            Ok(created) => Ok(PimItemAdded {
                etag: settled(created.change_key, &series),
                id: created.id,
                notes,
            }),
            Err(err) => Err(err.noted(notes)),
        }
    }
}

impl<V: NetIo + Yields<TimeWall>> PimEventUpdate<V> for MsgraphPimConfig {
    /// Reads the event, which the calendar must hold at the version given,
    /// then patches what the iCalendar changes of it and of its
    /// occurrences, noting the lines left out.
    ///
    /// Exchange moves a `changeKey` by itself about a second after a
    /// create, restamping the event: a version that moved is no conflict
    /// when the contents it was read with differ from those of now by
    /// their `DTSTAMP` and `LAST-MODIFIED` alone.
    async fn event_update(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimEventUpdateParams<'_>,
    ) -> Result<PimItemUpdated> {
        let within = read_within((None, None), today(io).await?)?;
        let mut notes = Vec::new();
        let update = async |http, auth: &_, user: &_| {
            replace(http, auth, user, &params.item, within, &mut notes).await
        };

        match session.run(io, update).await {
            Ok(etag) => Ok(PimItemUpdated { etag, notes }),
            Err(err) => Err(err.noted(notes)),
        }
    }
}

impl<V: NetIo> PimEventDelete<V> for MsgraphPimConfig {
    /// Deletes the event, which the calendar must hold, the whole series
    /// for a master. Given a version, the event must be at it.
    async fn event_delete(
        &self,
        io: Io<V>,
        session: &mut MsgraphSession,
        params: &PimEventDeleteParams<'_>,
    ) -> Result<PimItemDeleted> {
        let PimItemDeleteParams {
            collection,
            id,
            if_match,
        } = params.item;
        let delete = async |http, auth: &_, user: &_| {
            let current = held(http, auth, user, (collection, id)).await?;

            if conflicts(if_match, current.change_key.as_deref(), None, &[]) {
                return Err(changed(id));
            }

            let deleted = msgraph_event_delete(http, auth, user, id).await;
            deleted.map_err(event_error)?;
            Ok(PimItemDeleted::default())
        };

        session.run(io, delete).await
    }
}

/// Unsupported: a caller matches the events it lists.
impl<V> PimEventSearch<V> for MsgraphPimConfig {}

/// Every calendar of the mailbox, every page read.
async fn calendars(http: Io<Http>, auth: &SecretString, user: &str) -> Result<Vec<PimCollection>> {
    let params = MsgraphCalendarListParams {
        top: Some(CALENDARS_TOP),
        ..Default::default()
    };
    let listed = msgraph_calendar_list(http, auth, user, &params).await;
    let mut page = listed.map_err(failed)?.response;
    let mut calendars = Vec::new();

    loop {
        calendars.extend(page.value.into_iter().map(collection));

        let Some(next) = page.next_link else {
            return Ok(calendars);
        };
        let listed = msgraph_page_get(http, auth, &next, None).await;
        page = listed.map_err(failed)?.response;
    }
}

/// The lone events and the series masters of `calendar`, every page read,
/// each once.
async fn events(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    calendar: &str,
) -> Result<Vec<MsgraphEvent>> {
    let params = MsgraphEventListParams {
        top: Some(EVENTS_TOP),
        select: Some(MSGRAPH_EVENT_ICAL_SELECT),
        expand: Some(MSGRAPH_EVENT_STASH_EXPAND),
        ..Default::default()
    };
    let listed = msgraph_event_list(http, auth, user, Some(calendar), &params, None).await;
    let mut page = listed.map_err(failed)?.response;
    let mut events = Vec::new();

    loop {
        events.extend(page.value);

        let Some(next) = page.next_link else {
            return unique(events);
        };
        let listed = msgraph_event_list_from_link(http, auth, &next, None).await;
        page = listed.map_err(failed)?.response;
    }
}

/// Reads the event `id`, not found unless `calendar` holds it.
///
/// Graph answers an event through any calendar, so the calendar is asked
/// for the `iCalUId` of the event. It lists no occurrence: the one of a
/// series is asked by its master.
async fn held(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    (calendar, id): (&str, &str),
) -> Result<MsgraphEvent> {
    let elsewhere = |cause: PimError| {
        let text = format!("Item `{id}` not found in calendar `{calendar}`");
        cause.wrap(PimErrorCode::EventNotFound, text)
    };
    let missing = |err| match is_event_missing(&err) {
        true => elsewhere(err),
        false => err,
    };

    let event = fetch(http, auth, user, id).await.map_err(missing)?;
    let master = match event.series_master_id.as_deref() {
        Some(master) => Some(fetch(http, auth, user, master).await.map_err(missing)?),
        None => None,
    };
    let filed = master.as_ref().unwrap_or(&event);
    let uid = filed.ical_uid.as_deref().unwrap_or_default();

    let filter = format!("iCalUId eq '{}'", uid.replace('\'', "''"));
    let params = MsgraphEventListParams {
        select: Some("id"),
        filter: Some(&filter),
        ..Default::default()
    };
    let listed = msgraph_event_list(http, auth, user, Some(calendar), &params, None).await;
    let listed = listed.map_err(event_error).map_err(missing)?.response;

    if !listed.value.iter().any(|event| event.id == filed.id) {
        let cause = backend("Graph files the event in another calendar");
        return Err(elsewhere(cause));
    }

    Ok(event)
}

/// The event `id`, with everything the projection reads.
async fn fetch(http: Io<Http>, auth: &SecretString, user: &str, id: &str) -> Result<MsgraphEvent> {
    let select = Some(MSGRAPH_EVENT_ICAL_SELECT);
    let expand = Some(MSGRAPH_EVENT_STASH_EXPAND);
    let read = msgraph_event_get(http, auth, user, id, select, expand).await;
    Ok(read.map_err(event_error)?.response)
}

/// A listed event with its exceptions within `within`, a series master
/// read again by its id, a listing leaving out its cancelled occurrences.
async fn reread(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    event: MsgraphEvent,
    within: (Date, Date),
    notes: &mut Vec<PimNote>,
) -> Result<(MsgraphEvent, Vec<MsgraphEvent>)> {
    let event = match event.event_type {
        Some(MsgraphEventType::SeriesMaster) => fetch(http, auth, user, &event.id).await?,
        _ => event,
    };
    let exceptions = exceptions(http, auth, user, &event, within, notes).await?;
    Ok((event, exceptions))
}

/// The exceptions of a series, read from its instances within the days
/// `within`, the second excluded, a window Graph accepts at a time; none
/// for a lone event, nor, noted, for a series whose range does not read.
async fn exceptions(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    event: &MsgraphEvent,
    within: (Date, Date),
    notes: &mut Vec<PimNote>,
) -> Result<Vec<MsgraphEvent>> {
    if event.event_type != Some(MsgraphEventType::SeriesMaster) {
        return Ok(Vec::new());
    }

    let recurrence = event.recurrence.as_option();
    let windows = recurrence.and_then(|recurrence| recurrence.instance_windows(within));
    let Some(windows) = windows else {
        notes.push(PimNote::ExceptionsSkipped(event.id.clone()));
        return Ok(Vec::new());
    };

    let params = instance_params();
    let mut exceptions = Vec::new();

    for (start, end) in windows {
        let listed =
            msgraph_event_instance_list(http, auth, user, &event.id, &start, &end, &params);
        let mut page = listed.await.map_err(event_error)?.response;

        loop {
            let instances = page.value.into_iter();
            exceptions.extend(
                instances.filter(|event| event.event_type == Some(MsgraphEventType::Exception)),
            );

            let Some(next) = page.next_link else {
                break;
            };
            let listed = msgraph_event_list_from_link(http, auth, &next, None).await;
            page = listed.map_err(failed)?.response;
        }
    }

    unique(exceptions)
}

/// Creates `series` in `calendar`: its master, then the changes of its
/// occurrences. One refused deletes the series again, noted when it cannot
/// be.
async fn create(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    calendar: &str,
    series: &MsgraphEventSeries,
    notes: &mut Vec<PimNote>,
) -> Result<MsgraphEvent> {
    let created = msgraph_event_create(http, auth, user, Some(calendar), &series.master).await;
    let created = created.map_err(failed)?.response;

    if let Err(err) = change(http, auth, user, &created.id, &series.instances).await {
        if let Err(undo) = msgraph_event_delete(http, auth, user, &created.id).await {
            notes.push(PimNote::SeriesLeft {
                id: created.id,
                error: undo.to_string(),
            });
        }

        return Err(context("Cannot create the occurrences of the series", err));
    }

    Ok(created)
}

/// Writes what the contents of `item` change of the event, then of its
/// occurrences, answering its new version.
///
/// The event is compared over the days a read reads its exceptions within,
/// so that one outside of them is in neither and stays.
async fn replace(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    item: &PimItemUpdateParams<'_>,
    within: (Date, Date),
    notes: &mut Vec<PimNote>,
) -> Result<Option<String>> {
    let PimItemUpdateParams {
        collection,
        id,
        contents,
        if_match,
        read,
    } = *item;

    let current = held(http, auth, user, (collection, id)).await?;
    let exceptions = exceptions(http, auth, user, &current, within, notes).await?;
    let base = ical(&current, &exceptions);

    if conflicts(if_match, current.change_key.as_deref(), read, &base) {
        return Err(changed(id));
    }

    let series = MsgraphEventSeries::update_from_ical(contents, &base).map_err(invalid)?;
    notes.extend(left_out(&series));

    let updated = msgraph_event_update(http, auth, user, id, &series.master).await;
    let updated = updated.map_err(event_error)?.response;

    change(http, auth, user, id, &series.instances)
        .await
        .map_err(|err| {
            let text = "The series is updated, but not all of its occurrences";
            context(text, err)
        })?;

    Ok(settled(updated.change_key, &series))
}

/// Makes each change of `changes` on the instance Graph lists for it in the
/// series `master`: a cancelled occurrence deleted, an overridden one
/// patched.
///
/// A deletion whose instance is not listed is done already; a patch naming
/// an occurrence the series does not have is refused.
async fn change(
    http: Io<Http>,
    auth: &SecretString,
    user: &str,
    master: &str,
    changes: &[MsgraphEventInstanceChange],
) -> Result<()> {
    let params = instance_params();

    for change in changes {
        let (start, end) = &change.window;
        let listed = msgraph_event_instance_list(http, auth, user, master, start, end, &params);
        let mut page = listed.await.map_err(event_error)?.response;

        let instance = loop {
            if let Some(at) = page.value.iter().position(|i| change.is_instance(i)) {
                break Some(page.value.swap_remove(at));
            }

            let Some(next) = page.next_link else {
                break None;
            };
            let listed = msgraph_event_list_from_link(http, auth, &next, None).await;
            page = listed.map_err(failed)?.response;
        };

        match (instance, &change.action) {
            (None, MsgraphEventInstanceAction::Delete) => {}
            (None, MsgraphEventInstanceAction::Update(_)) => {
                let start = &change.original_start;
                let text = format!("Series `{master}` has no occurrence starting at {start}");
                return Err(backend(text));
            }
            (Some(instance), MsgraphEventInstanceAction::Delete) => {
                let deleted = msgraph_event_delete(http, auth, user, &instance.id).await;
                deleted.map_err(event_error)?;
            }
            (Some(instance), MsgraphEventInstanceAction::Update(patch)) => {
                let updated = msgraph_event_update(http, auth, user, &instance.id, patch).await;
                updated.map_err(event_error)?;
            }
        }
    }

    Ok(())
}

/// What a listing of the instances of a series asks.
fn instance_params() -> MsgraphEventListParams<'static> {
    MsgraphEventListParams {
        top: Some(EVENTS_TOP),
        select: Some(MSGRAPH_EVENT_ICAL_SELECT),
        ..Default::default()
    }
}

/// The body naming a calendar `name`.
fn named(name: &str) -> MsgraphCalendar {
    MsgraphCalendar {
        name: MsgraphField::Set(name.to_string()),
        ..Default::default()
    }
}

/// A Graph calendar, its id standing for a missing name. Graph spells an
/// unset colour as an empty one.
fn collection(calendar: MsgraphCalendar) -> PimCollection {
    let name = calendar.name.into_option();

    PimCollection {
        name: name.unwrap_or_else(|| calendar.id.clone()),
        id: calendar.id,
        description: None,
        color: calendar.hex_color.filter(|color| !color.is_empty()),
        default: calendar.is_default_calendar.unwrap_or_default(),
    }
}

/// An event of `calendar` and the exceptions of its series as an item at
/// the version of its `changeKey`.
fn item(calendar: &str, event: &MsgraphEvent, exceptions: &[MsgraphEvent]) -> PimItem {
    PimItem {
        id: event.id.clone(),
        collection: calendar.to_string(),
        etag: event.change_key.clone(),
        contents: Some(ical(event, exceptions)),
        summary: None,
    }
}

/// The iCalendar an event and the exceptions of its series project onto.
fn ical(event: &MsgraphEvent, exceptions: &[MsgraphEvent]) -> Vec<u8> {
    let exceptions = Vec::from_iter(exceptions);
    event.to_ical_series(&exceptions).into_bytes()
}

/// A note for each line of `series` Graph cannot hold.
fn left_out(series: &MsgraphEventSeries) -> Vec<PimNote> {
    let lines = series.left_out.iter().cloned();
    lines.map(PimNote::LeftOut).collect()
}

/// The version Graph answers the write of the master of `series` with, none
/// once its occurrences were changed after it.
fn settled(change_key: Option<String>, series: &MsgraphEventSeries) -> Option<String> {
    change_key.filter(|_| series.instances.is_empty())
}

/// The events without those a page boundary repeated, Graph overlapping
/// consecutive pages; one id at two versions is refused.
fn unique(events: Vec<MsgraphEvent>) -> Result<Vec<MsgraphEvent>> {
    let mut seen = BTreeMap::new();
    let mut unique = Vec::with_capacity(events.len());

    for event in events {
        match seen.get(&event.id) {
            None => {
                seen.insert(event.id.clone(), event.change_key.clone());
                unique.push(event);
            }
            Some(change_key) if *change_key == event.change_key => {}
            Some(_) => {
                let id = &event.id;
                return Err(backend(format!(
                    "Event `{id}` was listed twice at different revisions by Microsoft Graph"
                )));
            }
        }
    }

    Ok(unique)
}

/// Whether a write gated on `if_match` conflicts with the event, at the
/// version `current`: another version, unless the contents `read` with the
/// first differ from `base`, those of now, in their stamps alone.
fn conflicts(
    if_match: Option<&str>,
    current: Option<&str>,
    read: Option<&[u8]>,
    base: &[u8],
) -> bool {
    let Some(expected) = if_match else {
        return false;
    };

    current != Some(expected) && !read.is_some_and(|read| restamped_only(read, base))
}

/// Whether `a` and `b` hold one iCalendar but for their `DTSTAMP` and
/// `LAST-MODIFIED` lines, compared unfolded (RFC 5545 section 3.1).
fn restamped_only(a: &[u8], b: &[u8]) -> bool {
    let unfolded = |ical: &[u8]| {
        let ical = String::from_utf8_lossy(ical);
        ical.replace("\r\n ", "").replace("\r\n\t", "")
    };
    let kept = |line: &&str| {
        let name = line.split([':', ';']).next().unwrap_or_default();
        !name.eq_ignore_ascii_case("DTSTAMP") && !name.eq_ignore_ascii_case("LAST-MODIFIED")
    };

    let (a, b) = (unfolded(a), unfolded(b));
    a.lines().filter(kept).eq(b.lines().filter(kept))
}

/// The day it is, in UTC.
async fn today<V: Yields<TimeWall>>(io: Io<V>) -> Result<Date> {
    let now = io.wall().await;
    utc_day(now.as_secs() as i64)
}

/// The UTC day of an instant, in seconds since the Unix epoch.
fn utc_day(seconds: i64) -> Result<Date> {
    let instant = Timestamp::from_second(seconds).map_err(backend)?;
    Ok(instant.to_zoned_datetime(TimeZone::UTC).date())
}

/// The days of `window`, the second excluded, a side it leaves open
/// `None`. Its days are UTC ones and an event's those of its own zone, so
/// each side is a day wider.
fn window_days(window: &PimEventWindow<'_>) -> Result<(Option<Date>, Option<Date>)> {
    let day = |bound: Option<DateTime<Utc>>| {
        let bound = bound.map(|bound| utc_day(bound.timestamp()));
        bound.transpose()
    };

    let from = day(window.start)?.map(|day| day.checked_sub(1.day()));
    let to = day(window.end)?.map(|day| day.checked_add(1.day()));
    let from = from.transpose().map_err(backend)?;
    let to = to.transpose().map_err(backend)?;

    Ok((from, to))
}

/// The days a series is read for exceptions within, the second excluded:
/// those listed, a side left open reaching [`HORIZON_YEARS`] from today.
fn read_within((from, to): (Option<Date>, Option<Date>), today: Date) -> Result<(Date, Date)> {
    let years = HORIZON_YEARS.years();
    let from = match from {
        Some(from) => from,
        None => {
            let day = to.unwrap_or(today).min(today);
            day.checked_sub(years).map_err(backend)?
        }
    };
    let to = match to {
        Some(to) => to,
        None => from.max(today).checked_add(years).map_err(backend)?,
    };

    Ok((from, to))
}

/// Whether a listed event may have an occurrence within the days given:
/// not a series ending before the first or starting on or after the second.
fn reaches(event: &MsgraphEvent, (from, to): (Option<Date>, Option<Date>)) -> bool {
    if event.event_type != Some(MsgraphEventType::SeriesMaster) {
        return true;
    }

    let recurrence = event.recurrence.as_option();
    let Some((start, end)) = recurrence.and_then(|recurrence| recurrence.bounds()) else {
        return true;
    };

    let ended = matches!((end, from), (Some(end), Some(from)) if end < from);
    let later = matches!(to, Some(to) if start >= to);
    !ended && !later
}

/// A request that failed, coded as [`MsgraphPimConfig::calendar_error_code`]
/// reads it.
fn failed(err: MsgraphSendError) -> PimError {
    let code = MsgraphPimConfig::calendar_error_code(&err);
    let mut err = pim::failed(err);
    err.code = code;
    err
}

/// The failure of the creation of the calendar `name`, a duplicate worded
/// so, the answer of Graph kept as sources.
fn create_error(name: &str, err: MsgraphSendError) -> PimError {
    let err = failed(err);

    match err.code {
        PimErrorCode::CalendarDuplicate => {
            let text = format!("Cannot create calendar `{name}`: it exists already");
            err.wrap(PimErrorCode::CalendarDuplicate, text)
        }
        _ => err,
    }
}

/// The failure of a request naming one event, not found when Graph knows
/// none, in the words of Graph.
fn event_error(err: MsgraphSendError) -> PimError {
    let missing = is_missing(&err);
    let mut err = failed(err);

    if missing {
        err.code = PimErrorCode::EventNotFound;
    }

    err
}

/// The failure of the read of an event, said so unless it is not found.
fn read_error((calendar, id): (&str, &str), err: PimError) -> PimError {
    match is_event_missing(&err) {
        true => err,
        false => context(format!("Read item `{id}` from calendar `{calendar}`"), err),
    }
}

/// The error of the listed event `id` that could not be read again, under
/// the code of what refused it, a token refused naming none.
fn unreadable(id: &str, err: PimError) -> PimError {
    let code = match err.code {
        PimErrorCode::Backend | PimErrorCode::Secret => PimErrorCode::EventUnreadable,
        code => code,
    };
    err.wrap(code, format!("Cannot read event `{id}` again"))
}

/// The failure `err` under `text`, its code kept.
fn context(text: impl ToString, err: PimError) -> PimError {
    let code = err.code;
    err.wrap(code, text)
}

/// Whether a failure says that Graph knows no such event.
fn is_event_missing(err: &PimError) -> bool {
    matches!(err.code, PimErrorCode::EventNotFound)
}

/// The refusal of a write gated on a version the event no longer has.
fn changed(id: &str) -> PimError {
    let text = format!("Item `{id}` changed on Microsoft Graph since it was read");
    PimError::new(PimErrorCode::PreconditionFailed, text)
}

/// The failure of contents that project onto no event.
fn invalid(err: MsgraphEventIcalError) -> PimError {
    PimError::caused(PimErrorCode::Backend, &err)
}

#[cfg(test)]
mod tests {
    use core::slice;

    use alloc::{boxed::Box, vec};

    use io_pim::{calendar::PimSendUpdates, collection::PimItemAddParams};
    use serde_json::{Value, json};

    use crate::{
        pim::{
            calendar::*,
            hand::{IO, backend, hand, http, ok},
        },
        v1::send::MsgraphApiError,
    };

    /// A weekly series cancelling its second occurrence and moving its
    /// third, `lines` added to its master.
    fn series(lines: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\n\
             BEGIN:VEVENT\r\nUID:s@example.org\r\nDTSTAMP:20261101T000000Z\r\n\
             DTSTART:20261102T090000Z\r\nDTEND:20261102T093000Z\r\n\
             RRULE:FREQ=WEEKLY;COUNT=4\r\nEXDATE:20261109T090000Z\r\n{lines}\
             SUMMARY:Standup\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s@example.org\r\n\
             DTSTAMP:20261101T000000Z\r\nRECURRENCE-ID:20261116T090000Z\r\n\
             DTSTART:20261116T100000Z\r\nDTEND:20261116T103000Z\r\n\
             SUMMARY:Standup moved\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    /// A lone event, `lines` added.
    fn lone(lines: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\n\
             BEGIN:VEVENT\r\nUID:e@example.org\r\nDTSTAMP:20261101T000000Z\r\n\
             DTSTART:20261201T090000Z\r\nDTEND:20261201T100000Z\r\n{lines}\
             SUMMARY:Retro\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    /// The request lines of `written`, their paths past `/v1.0/me/`, the
    /// body a request before ends with cut off.
    fn sent(written: &str) -> Vec<String> {
        let lines = written
            .lines()
            .filter_map(|line| line.strip_suffix(" HTTP/1.1"));
        let lines = lines.map(|line| line.rsplit('}').next().unwrap_or_default());
        lines.map(|line| line.replace("/v1.0/me/", "")).collect()
    }

    /// The request lines of `written`, their queries dropped.
    fn paths(written: &str) -> Vec<String> {
        let path = |line: String| line.split('?').next().unwrap_or_default().to_string();
        sent(written).into_iter().map(path).collect()
    }

    /// The JSON body of the last request of `written`.
    fn body(written: &str) -> Value {
        let (_, body) = written.rsplit_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap()
    }

    /// A Graph refusal of `status` under `code`.
    fn refused(status: &str, code: &str) -> Vec<u8> {
        let error = json!({ "error": { "code": code, "message": "Refused" } });
        http(status, error)
    }

    fn denied() -> Vec<u8> {
        refused("403 Forbidden", "ErrorAccessDenied")
    }

    fn missing() -> Vec<u8> {
        refused("404 Not Found", "ErrorItemNotFound")
    }

    fn deleted() -> Vec<u8> {
        b"HTTP/1.1 204 No Content\r\n\r\n".to_vec()
    }

    /// The answer of a calendar holding the event asked.
    fn holding() -> Vec<u8> {
        page(&[json!({ "id": "E1" })], None)
    }

    fn page(values: &[Value], next: Option<&str>) -> Vec<u8> {
        let mut page = json!({ "value": values });
        if let Some(next) = next {
            page["@odata.nextLink"] = json!(next);
        }
        ok(page)
    }

    /// An event of an hour on 2026-12-01 at the version `key`, last
    /// modified at the second `stamp`.
    fn event(id: &str, key: &str, subject: &str, stamp: &str) -> Value {
        json!({
            "id": id, "iCalUId": format!("uid-{id}"), "changeKey": key, "subject": subject,
            "lastModifiedDateTime": format!("2026-11-18T19:55:{stamp}Z"),
            "start": { "dateTime": "2026-12-01T09:00:00", "timeZone": "UTC" },
            "end": { "dateTime": "2026-12-01T10:00:00", "timeZone": "UTC" },
        })
    }

    /// The master of a series every Monday over `range`.
    fn master(id: &str, range: Value) -> Value {
        json!({
            "id": id, "iCalUId": format!("uid-{id}"), "changeKey": "k1",
            "subject": "Weekly", "type": "seriesMaster",
            "start": { "dateTime": "2026-11-02T09:00:00", "timeZone": "UTC" },
            "end": { "dateTime": "2026-11-02T09:30:00", "timeZone": "UTC" },
            "recurrence": {
                "pattern": { "type": "weekly", "interval": 1, "daysOfWeek": ["monday"] },
                "range": range,
            },
        })
    }

    fn endless() -> Value {
        json!({ "type": "noEnd", "startDate": "2026-11-02" })
    }

    /// The occurrence of 2026-11-16 moved to the day after.
    fn moved() -> Value {
        json!({
            "id": "S1-x", "changeKey": "k1", "subject": "Weekly moved",
            "type": "exception", "seriesMasterId": "S1",
            "originalStart": "2026-11-16T09:00:00Z",
            "start": { "dateTime": "2026-11-17T09:00:00", "timeZone": "UTC" },
            "end": { "dateTime": "2026-11-17T09:30:00", "timeZone": "UTC" },
        })
    }

    fn parsed(event: Value) -> MsgraphEvent {
        serde_json::from_value(event).unwrap()
    }

    fn at(instant: &str) -> Option<DateTime<Utc>> {
        Some(instant.parse().unwrap())
    }

    fn list(
        scope: PimEventScope<'_>,
        kind: Option<PimComponentKind>,
        reads: &[Vec<u8>],
    ) -> (Result<PimItems>, String) {
        let (config, mut session) = backend();
        let params = PimEventListParams {
            calendar: "cal",
            kind,
            scope,
        };
        hand(reads, config.event_list(IO, &mut session, &params))
    }

    fn get(reads: &[Vec<u8>]) -> (Result<PimItemRead>, String) {
        let (config, mut session) = backend();
        let params = PimItemGetParams {
            collection: "cal",
            id: "E1",
        };
        hand(reads, config.event_get(IO, &mut session, &params))
    }

    fn add(contents: &str, reads: &[Vec<u8>]) -> (Result<PimItemAdded>, String) {
        let (config, mut session) = backend();
        let params = PimEventAddParams {
            item: PimItemAddParams {
                collection: "cal",
                contents: contents.as_bytes(),
            },
            name: Some("ignored.ics"),
            send_updates: Some(PimSendUpdates::None),
        };
        hand(reads, config.event_add(IO, &mut session, &params))
    }

    fn update(
        contents: &str,
        (if_match, read): (Option<&str>, Option<&[u8]>),
        reads: &[Vec<u8>],
    ) -> (Result<PimItemUpdated>, String) {
        let (config, mut session) = backend();
        let params = PimEventUpdateParams {
            item: PimItemUpdateParams {
                collection: "cal",
                id: "E1",
                contents: contents.as_bytes(),
                if_match,
                read,
            },
            send_updates: None,
        };
        hand(reads, config.event_update(IO, &mut session, &params))
    }

    fn delete(if_match: Option<&str>, reads: &[Vec<u8>]) -> (Result<PimItemDeleted>, String) {
        let (config, mut session) = backend();
        let params = PimEventDeleteParams {
            item: PimItemDeleteParams {
                collection: "cal",
                id: "E1",
                if_match,
            },
            send_updates: None,
        };
        hand(reads, config.event_delete(IO, &mut session, &params))
    }

    fn ids(items: &[PimItem]) -> Vec<&str> {
        items.iter().map(|item| &*item.id).collect()
    }

    fn text(item: &PimItem) -> &str {
        str::from_utf8(item.contents.as_deref().unwrap()).unwrap()
    }

    #[test]
    fn a_note_fits_a_line_and_the_search_is_left_out() {
        for (row, support) in CAPABILITIES {
            if let Partial(note) | Not(note) = support {
                assert!(note.chars().count() <= 50, "{row:?}: {note}");
            }
            assert!(!matches!(row, C::EventSearch));
        }
    }

    /// The unset colour of Graph reads as none, and its default calendar is
    /// the default one.
    #[test]
    fn every_page_of_calendars_is_listed() {
        let next = "https://graph.microsoft.com/v1.0/me/calendars?$skip=100";
        let first = json!({
            "id": "A", "name": "Calendar", "hexColor": "", "isDefaultCalendar": true,
        });
        let last = json!({ "id": "B", "hexColor": "#ff0000" });
        let reads = [page(&[first], Some(next)), page(&[last], None)];

        let (config, mut session) = backend();
        let list = config.calendar_list(IO, &mut session, &PimCollectionListParams);
        let (listed, written) = hand(&reads, list);

        let calendar = |id: &str, name: &str, color: Option<&str>, default| PimCollection {
            id: id.to_string(),
            name: name.to_string(),
            description: None,
            color: color.map(ToString::to_string),
            default,
        };
        assert_eq!(
            listed.unwrap().collections,
            [
                calendar("A", "Calendar", None, true),
                calendar("B", "B", Some("#ff0000"), false),
            ]
        );
        assert_eq!(
            sent(&written),
            ["GET calendars?%24top=100", "GET calendars?$skip=100"]
        );
    }

    #[test]
    fn a_calendar_is_created_under_the_id_graph_gives() {
        let create = |description, answer: &[Vec<u8>]| {
            let (config, mut session) = backend();
            let params = PimCollectionCreateParams {
                id: Some("work"),
                name: "Work",
                description,
                color: None,
            };
            let create = config.calendar_create(IO, &mut session, &params);
            hand(answer, create)
        };

        let created = http("201 Created", json!({ "id": "K1", "name": "Work" }));
        let (created, written) = create(None, &[created]);
        assert_eq!(created.unwrap().id, "K1");
        assert_eq!(sent(&written), ["POST calendars"]);
        assert_eq!(body(&written), json!({ "name": "Work" }));

        let (created, written) = create(Some("d"), &[]);
        assert_eq!(created.unwrap_err().text, NAME_ALONE);
        assert_eq!(written, "");

        let namesake = refused("409 Conflict", "ErrorFolderExists");
        let err = create(None, &[namesake]).0.unwrap_err();
        assert_eq!(err.code.name(), "calendar-duplicate");
        assert_eq!(err.text, "Cannot create calendar `Work`: it exists already");
        assert_eq!(
            err.sources,
            ["Microsoft Graph API returned HTTP 409 (ErrorFolderExists): Refused"]
        );

        let err = create(None, &[denied()]).0.unwrap_err();
        assert_eq!(err.code.name(), "permission-denied");
        assert!(err.sources.is_empty());
    }

    #[test]
    fn a_calendar_takes_a_name_alone() {
        let update = |name, color, answer: &[Vec<u8>]| {
            let (config, mut session) = backend();
            let params = PimCollectionUpdateParams {
                id: "K1",
                name,
                description: None,
                color,
            };
            let update = config.calendar_update(IO, &mut session, &params);
            hand(answer, update)
        };

        let (updated, written) = update(None, None, &[]);
        updated.unwrap();
        assert_eq!(written, "");

        let (updated, written) = update(Some("Work"), Some(None), &[]);
        assert_eq!(updated.unwrap_err().text, NAME_ALONE);
        assert_eq!(written, "");

        let (updated, written) = update(Some("Work"), None, &[ok(json!({ "id": "K1" }))]);
        updated.unwrap();
        assert_eq!(sent(&written), ["PATCH calendars/K1"]);
        assert_eq!(body(&written), json!({ "name": "Work" }));

        let namesake = refused("409 Conflict", "ErrorFolderExists");
        let err = update(Some("Work"), None, &[namesake]).0.unwrap_err();
        assert_eq!(err.code.name(), "calendar-duplicate");
        assert!(err.text.contains("HTTP 409"), "{}", err.text);
    }

    #[test]
    fn a_calendar_is_deleted_with_its_events() {
        let (config, mut session) = backend();
        let params = PimCollectionDeleteParams { id: "K1" };
        let delete = config.calendar_delete(IO, &mut session, &params);
        let (done, written) = hand(&[deleted()], delete);
        done.unwrap();
        assert_eq!(sent(&written), ["DELETE calendars/K1"]);

        let delete = config.calendar_delete(IO, &mut session, &params);
        let err = hand(&[missing()], delete).0.unwrap_err();
        assert_eq!(err.code.name(), "backend");
    }

    #[test]
    fn another_kind_lists_nothing_and_asks_nothing() {
        let scope = PimEventScope::Page {
            skip: 0,
            take: None,
        };
        let (listed, written) = list(scope, Some(PimComponentKind::Todo), &[]);
        let listed = listed.unwrap();
        assert!(listed.items.is_empty() && listed.errors.is_empty() && !listed.more);
        assert_eq!(written, "");
    }

    /// The master read by id tells the occurrence cancelled, its instances
    /// the one moved.
    #[test]
    fn a_series_is_listed_as_one_icalendar() {
        let mut full = master("S1", endless());
        full["cancelledOccurrences"] = json!(["OID.S1.2026-11-09"]);
        let occurrence = json!({ "id": "S1-o", "type": "occurrence" });
        let reads = [
            page(
                &[event("L1", "k1", "Retro", "26"), master("S1", endless())],
                None,
            ),
            ok(full),
            page(&[occurrence, moved()], None),
            page(&[], None),
        ];
        let uid = PimEventScope::Uid("s@example.org");
        let (listed, written) = list(uid, Some(PimComponentKind::Event), &reads);

        let listed = listed.unwrap();
        assert_eq!(ids(&listed.items), ["L1", "S1"]);
        let item = &listed.items[1];
        assert_eq!(
            (&*item.collection, item.etag.as_deref()),
            ("cal", Some("k1"))
        );
        let contents = text(item);
        assert_eq!(contents.matches("BEGIN:VEVENT").count(), 2, "{contents}");
        assert!(contents.contains("EXDATE"), "{contents}");
        assert!(contents.contains("RECURRENCE-ID"), "{contents}");
        assert!(contents.contains("SUMMARY:Weekly moved"), "{contents}");

        assert_eq!(
            paths(&written),
            [
                "GET calendars/cal/events",
                "GET events/S1",
                "GET events/S1/instances",
                "GET events/S1/instances",
            ]
        );
        let sent = sent(&written);
        assert!(sent[0].contains("%24top=500"), "{}", sent[0]);
        assert!(sent[2].contains("startDateTime=2026-11-02T"), "{}", sent[2]);
        assert!(sent[3].contains("endDateTime=2031-11-18T"), "{}", sent[3]);
    }

    /// The series refused holds its place on the page naming it, the event
    /// past a page being the next one's.
    #[test]
    fn a_page_reads_its_own_series_alone() {
        let listed = page(
            &[
                event("L1", "k1", "Retro", "26"),
                master("S1", endless()),
                event("L2", "k1", "Retro", "26"),
                master("S2", endless()),
            ],
            None,
        );
        let one = |skip| PimEventScope::Page {
            skip,
            take: Some(1),
        };

        let (first, written) = list(one(0), None, &[listed.clone(), denied()]);
        let first = first.unwrap();
        assert_eq!((ids(&first.items), first.more), (vec!["L1"], true));
        assert!(first.errors.is_empty());
        assert_eq!(
            paths(&written),
            ["GET calendars/cal/events", "GET events/S1"]
        );

        let (second, _) = list(one(1), None, &[listed.clone(), denied()]);
        let second = second.unwrap();
        assert!(second.items.is_empty() && second.more);
        let [(id, err)] = &second.errors[..] else {
            panic!("one error");
        };
        assert_eq!(id.as_deref(), Some("S1"));
        assert_eq!(err.code.name(), "permission-denied");
        assert_eq!(err.text, "Cannot read event `S1` again");
        assert_eq!(
            err.sources,
            ["Microsoft Graph API returned HTTP 403 (ErrorAccessDenied): Refused"]
        );

        let (last, _) = list(one(3), None, &[listed, missing()]);
        let last = last.unwrap();
        assert!(last.items.is_empty() && last.errors.is_empty() && !last.more);
    }

    #[test]
    fn a_listing_without_a_take_names_its_errors_once() {
        let events = [master("S1", endless()), event("L1", "k1", "Retro", "26")];
        let events = page(&events, None);
        let rest = |skip| {
            let scope = PimEventScope::Page { skip, take: None };
            let reads = [events.clone(), refused("401 Unauthorized", "InvalidToken")];
            list(scope, None, &reads).0.unwrap()
        };

        let whole = rest(0);
        assert_eq!(ids(&whole.items), ["L1"]);
        assert_eq!(whole.errors[0].1.code.name(), "event-unreadable");
        let later = rest(1);
        assert!(later.items.is_empty() && later.errors.is_empty() && !later.more);
    }

    /// Neither the series ended before the window nor the one starting
    /// after it is read again; the current one is, within the window.
    #[test]
    fn a_window_reads_the_series_reaching_it_alone() {
        let range = |start: &str, end: &str| {
            json!({
                "type": "endDate", "startDate": start, "endDate": end,
            })
        };
        let old = json!({ "type": "noEnd", "startDate": "2019-01-07" });
        let reads = [
            page(
                &[
                    master("ended", range("2024-01-01", "2026-11-14")),
                    master("later", range("2026-11-24", "2026-12-30")),
                    master("S1", old.clone()),
                ],
                None,
            ),
            ok(master("S1", old)),
            page(&[moved()], None),
        ];
        let window = PimEventWindow {
            start: at("2026-11-16T05:00:00Z"),
            end: at("2026-11-23T05:00:00Z"),
            zone: Some("America/New_York"),
        };
        let (listed, written) = list(PimEventScope::Window(window), None, &reads);

        let listed = listed.unwrap();
        assert_eq!(ids(&listed.items), ["S1"]);
        assert!(text(&listed.items[0]).contains("SUMMARY:Weekly moved"));
        let sent = sent(&written);
        assert_eq!(sent.len(), 3);
        let instances = &sent[2];
        assert!(
            instances.contains("startDateTime=2026-11-15T00%3A00%3A00Z"),
            "{instances}"
        );
        assert!(
            instances.contains("endDateTime=2026-11-24T00%3A00%3A00Z"),
            "{instances}"
        );
    }

    #[test]
    fn a_side_left_open_reaches_five_years_from_today() {
        let day = |day: &str| day.parse::<Date>().unwrap();
        let today = day("2026-11-18");
        let within = |from: Option<&str>, to: Option<&str>| {
            read_within((from.map(day), to.map(day)), today).unwrap()
        };

        assert_eq!(within(None, None), (day("2021-11-18"), day("2031-11-18")));
        let past = (day("2015-01-01"), day("2020-01-01"));
        assert_eq!(within(None, Some("2020-01-01")), past);
        let future = (day("2030-01-01"), day("2035-01-01"));
        assert_eq!(within(Some("2030-01-01"), None), future);
    }

    #[test]
    fn an_event_repeated_across_pages_lists_once() {
        let next = "https://graph.microsoft.com/v1.0/me/calendars/cal/events?$skip=1";
        let repeated = |key| {
            let first = page(&[event("A", "k1", "Retro", "26")], Some(next));
            let events = [
                event("A", key, "Retro", "26"),
                event("B", "k1", "Retro", "26"),
            ];
            let scope = PimEventScope::Page {
                skip: 0,
                take: None,
            };
            list(scope, None, &[first, page(&events, None)]).0
        };

        assert_eq!(ids(&repeated("k1").unwrap().items), ["A", "B"]);
        assert_eq!(
            repeated("k2").unwrap_err().text,
            "Event `A` was listed twice at different revisions by Microsoft Graph"
        );
    }

    /// Graph answers the event through any calendar, its listing alone
    /// telling which one holds it.
    #[test]
    fn an_event_of_another_calendar_is_not_found_and_not_written() {
        let current = || ok(event("E1", "k1", "Retro", "26"));
        let copy = json!({ "id": "E2" });
        let elsewhere = "Graph files the event in another calendar";
        let refusal = "Microsoft Graph API returned HTTP 404 (ErrorItemNotFound): Refused";

        for (reads, source) in [
            (vec![missing()], refusal),
            (vec![current(), missing()], refusal),
            (vec![current(), page(&[], None)], elsewhere),
            (vec![current(), page(&[copy], None)], elsewhere),
        ] {
            let (read, read_sent) = get(&reads);
            let (updated, update_sent) = update(&lone(""), (None, None), &reads);
            let (deleted, delete_sent) = delete(None, &reads);
            let errs = [
                read.unwrap_err(),
                updated.unwrap_err(),
                deleted.unwrap_err(),
            ];

            for err in errs {
                assert_eq!(err.code.name(), "event-not-found");
                assert_eq!(err.text, "Item `E1` not found in calendar `cal`");
                assert_eq!(err.sources, [source]);
            }
            for written in [read_sent, update_sent, delete_sent] {
                let asked = ["GET events/E1", "GET calendars/cal/events"];
                assert_eq!(paths(&written), asked[..reads.len()]);
            }
        }
    }

    #[test]
    fn a_calendar_is_asked_for_the_uid_of_the_event() {
        let mut quoted = event("E1", "k1", "Retro", "26");
        quoted["iCalUId"] = json!("o'clock");
        let (read, written) = get(&[ok(quoted), holding()]);
        read.unwrap();
        assert_eq!(
            sent(&written)[1],
            "GET calendars/cal/events?%24select=id&%24filter=iCalUId+eq+%27o%27%27clock%27"
        );
    }

    /// A calendar lists the master of a series alone.
    #[test]
    fn an_occurrence_is_held_by_the_calendar_of_its_series() {
        let mut occurrence = event("E1", "k1", "Retro", "26");
        occurrence["seriesMasterId"] = json!("S1");
        let series = || ok(master("S1", endless()));
        let holding = page(&[json!({ "id": "S1" })], None);

        let (read, written) = get(&[ok(occurrence.clone()), series(), holding]);
        assert_eq!(read.unwrap().item.id, "E1");
        let sent = sent(&written);
        assert!(sent[1].starts_with("GET events/S1?"), "{}", sent[1]);
        assert!(sent[2].ends_with("eq+%27uid-S1%27"), "{}", sent[2]);

        let (read, _) = get(&[ok(occurrence), series(), page(&[], None)]);
        assert_eq!(read.unwrap_err().code.name(), "event-not-found");
    }

    #[test]
    fn a_refused_read_says_what_was_read() {
        let err = get(&[denied()]).0.unwrap_err();
        assert_eq!(err.code.name(), "permission-denied");
        assert_eq!(err.text, "Read item `E1` from calendar `cal`");
        assert_eq!(err.sources.len(), 1);

        let malformed = refused("400 Bad Request", "ErrorInvalidIdMalformed");
        let err = get(&[malformed]).0.unwrap_err();
        assert_eq!(err.code.name(), "event-not-found");
        assert!(err.sources[0].contains("HTTP 400"), "{:?}", err.sources);
    }

    #[test]
    fn the_exceptions_of_a_range_that_does_not_read_are_skipped() {
        let series = master("E1", json!({ "type": "noEnd", "startDate": "soon" }));
        let (read, written) = get(&[ok(series), holding()]);
        let read = read.unwrap();
        assert_eq!(read.notes, [PimNote::ExceptionsSkipped("E1".to_string())]);
        assert!(text(&read.item).contains("SUMMARY:Weekly"));
        assert_eq!(sent(&written).len(), 2);
    }

    /// The version of the master is not given, its occurrences being
    /// changed after it.
    #[test]
    fn a_series_is_added_as_its_master_then_its_occurrences() {
        let second = json!({ "id": "I2", "originalStart": "2026-11-09T09:00:00Z" });
        let third = json!({ "id": "I3", "originalStart": "2026-11-16T09:00:00Z" });
        let created = http("201 Created", json!({ "id": "M", "changeKey": "k1" }));
        let reads = [
            created,
            page(&[second], None),
            deleted(),
            page(&[third], None),
            ok(json!({ "id": "I3" })),
        ];
        let rdate = "RDATE:20261225T090000Z";
        let (added, written) = add(&series(&format!("{rdate}\r\n")), &reads);

        let added = added.unwrap();
        assert_eq!((&*added.id, added.etag), ("M", None));
        assert_eq!(added.notes, [PimNote::LeftOut(rdate.to_string())]);
        assert_eq!(
            paths(&written),
            [
                "POST calendars/cal/events",
                "GET events/M/instances",
                "DELETE events/I2",
                "GET events/M/instances",
                "PATCH events/I3",
            ]
        );
    }

    #[test]
    fn a_series_whose_occurrence_is_refused_is_deleted_again() {
        let failed = |undo: Vec<u8>| {
            let created = http("201 Created", json!({ "id": "M" }));
            let reads = [created, denied(), undo];
            let (added, written) = add(&series("EXRULE:FREQ=DAILY\r\n"), &reads);
            assert_eq!(
                paths(&written).last().map(String::as_str),
                Some("DELETE events/M")
            );
            added.unwrap_err()
        };
        let left_out = PimNote::LeftOut("EXRULE:FREQ=DAILY".to_string());

        let err = failed(deleted());
        assert_eq!(err.code.name(), "permission-denied");
        assert_eq!(err.text, "Cannot create the occurrences of the series");
        assert_eq!(err.sources.len(), 1);
        assert_eq!(err.notes(), slice::from_ref(&left_out));

        let err = failed(refused("500 Internal Server Error", "ErrorInternal"));
        assert_eq!(err.code.name(), "permission-denied");
        let left = PimNote::SeriesLeft {
            id: "M".to_string(),
            error: "Microsoft Graph API returned HTTP 500 (ErrorInternal): Refused".to_string(),
        };
        assert_eq!(err.notes(), [left_out, left]);
    }

    #[test]
    fn contents_that_are_no_event_are_refused_before_any_request() {
        let todo = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTODO\r\nUID:t\r\n\
            END:VTODO\r\nEND:VCALENDAR\r\n";
        let floating = lone("").replace("DTSTART:20261201T090000Z", "DTSTART:20261201T090000");

        for contents in [todo, &floating, "nope"] {
            let (added, written) = add(contents, &[]);
            let err = added.unwrap_err();
            assert_eq!(err.code.name(), "backend");
            let refusal = MsgraphEventSeries::create_from_ical(contents.as_bytes());
            assert_eq!(err.text, refusal.unwrap_err().to_string());
            assert_eq!(written, "");
        }
    }

    /// The meeting asked in the contents is asked of Graph.
    #[test]
    fn a_lone_event_is_added_with_its_meeting_and_its_version() {
        let created = http("201 Created", json!({ "id": "E1", "changeKey": "k1" }));
        let contents = lone("X-PIMDIR-ONLINE-MEETING:TRUE\r\n");
        let (added, written) = add(&contents, &[created]);

        let added = added.unwrap();
        assert_eq!((&*added.id, added.etag.as_deref()), ("E1", Some("k1")));
        assert!(added.notes.is_empty());
        assert_eq!(sent(&written), ["POST calendars/cal/events"]);
        let body = body(&written);
        assert_eq!(body["isOnlineMeeting"], json!(true), "{body}");
        assert_eq!(body["subject"], "Retro", "{body}");
    }

    /// Against the contents read, a version Exchange moved by restamping
    /// the event is no conflict, one whose event changed is, as is any that
    /// moved without them.
    #[test]
    fn a_restamped_event_is_no_conflict_with_the_contents_read() {
        let read = ical(&parsed(event("E1", "k1", "Standup", "26")), &[]);
        let restamped = event("E1", "k2", "Standup", "27");
        let renamed = event("E1", "k2", "Planning", "27");
        let edited = str::from_utf8(&read).unwrap().replace("Standup", "Retro");

        let gate = (Some("k1"), Some(&*read));
        let patched = ok(json!({ "id": "E1", "changeKey": "k3" }));
        let reads = [ok(restamped.clone()), holding(), patched];
        let (updated, written) = update(&edited, gate, &reads);
        assert_eq!(updated.unwrap().etag.as_deref(), Some("k3"));
        assert_eq!(
            paths(&written),
            [
                "GET events/E1",
                "GET calendars/cal/events",
                "PATCH events/E1"
            ]
        );
        assert_eq!(body(&written), json!({ "subject": "Retro" }));

        for (gate, current) in [(gate, renamed), ((Some("k1"), None), restamped)] {
            let (updated, written) = update(&edited, gate, &[ok(current), holding()]);
            let err = updated.unwrap_err();
            assert_eq!(err.code.name(), "precondition-failed");
            assert_eq!(
                err.text,
                "Item `E1` changed on Microsoft Graph since it was read"
            );
            assert!(err.sources.is_empty());
            assert_eq!(sent(&written).len(), 2);
        }
    }

    #[test]
    fn a_series_updated_in_part_says_so() {
        let mut current = master("E1", endless());
        current["subject"] = json!("Standup");
        let contents = ical(&parsed(current.clone()), &[]);
        let contents = String::from_utf8(contents).unwrap();
        let contents = contents.replace(
            "SUMMARY:Standup",
            "RDATE:20261225T090000Z\r\nEXDATE:20261109T090000Z\r\nSUMMARY:Standup",
        );

        let reads = [
            ok(current),
            holding(),
            page(&[], None),
            page(&[], None),
            ok(json!({ "id": "E1", "changeKey": "k2" })),
            refused("429 Too Many Requests", "ApplicationThrottled"),
        ];
        let (updated, written) = update(&contents, (None, None), &reads);
        let err = updated.unwrap_err();
        assert_eq!(err.code.name(), "rate-limited");
        assert_eq!(
            err.text,
            "The series is updated, but not all of its occurrences"
        );
        assert_eq!(err.sources.len(), 1);
        let line = "RDATE:20261225T090000Z".to_string();
        assert_eq!(err.notes(), [PimNote::LeftOut(line)]);
        assert_eq!(paths(&written)[4], "PATCH events/E1");
    }

    /// A cancelled occurrence not listed is gone already; an overridden one
    /// is no occurrence of the series.
    #[test]
    fn an_occurrence_the_series_does_not_have_is_refused() {
        let created = http("201 Created", json!({ "id": "M" }));
        let reads = [created, page(&[], None), page(&[], None), deleted()];
        let err = add(&series(""), &reads).0.unwrap_err();
        assert_eq!(
            err.sources,
            ["Series `M` has no occurrence starting at 2026-11-16T09:00:00Z"]
        );
    }

    #[test]
    fn a_deletion_at_another_version_is_refused() {
        let current = || ok(event("E1", "k1", "Retro", "26"));

        for gate in [None, Some("k1")] {
            let (done, written) = delete(gate, &[current(), holding(), deleted()]);
            done.unwrap();
            let asked = [
                "GET events/E1",
                "GET calendars/cal/events",
                "DELETE events/E1",
            ];
            assert_eq!(paths(&written), asked);
        }

        let (done, written) = delete(Some("k0"), &[current(), holding()]);
        assert_eq!(done.unwrap_err().code.name(), "precondition-failed");
        assert_eq!(sent(&written).len(), 2);
    }

    #[test]
    fn a_refusal_is_coded() {
        let read = |status, code: &str| {
            let answer = json!({ "error": { "code": code, "message": "Refused" } }).to_string();
            let err = MsgraphApiError::parse(status, [], answer.as_bytes());
            MsgraphSendError::Api(Box::new(err))
        };
        let code = |status, code: &str| {
            let err = read(status, code);
            let known = MsgraphPimConfig::calendar_error_code(&err).name();
            assert_eq!(known, failed(read(status, code)).code.name());
            event_error(err).code.name()
        };

        assert_eq!(code(404, "ErrorItemNotFound"), "event-not-found");
        assert_eq!(code(400, "ErrorInvalidIdMalformed"), "event-not-found");
        assert_eq!(code(400, "ErrorInvalidRequest"), "backend");
        assert_eq!(code(401, "InvalidToken"), "secret");
        assert_eq!(code(403, "ErrorAccessDenied"), "permission-denied");
        assert_eq!(code(409, "ErrorFolderExists"), "calendar-duplicate");
        assert_eq!(
            code(412, "ErrorIrresolvableConflict"),
            "precondition-failed"
        );
        assert_eq!(code(412, "ErrorQuotaExceeded"), "quota-exceeded");
        assert_eq!(code(429, "ApplicationThrottled"), "rate-limited");
        assert_eq!(code(507, "ErrorQuotaExceeded"), "quota-exceeded");
        assert_eq!(code(500, "ErrorInternalServerError"), "backend");
    }
}
