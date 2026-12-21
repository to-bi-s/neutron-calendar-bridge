//! The calls that write, for both programs here: names and inputs as the TypeScript library has them.

use proton_calendar::{Client, Error, client, ical::Component};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub fn give(value: impl Serialize) -> Result<Value, Error> {
    serde_json::to_value(value).map_err(|error| Error::Other(error.to_string()))
}

pub fn take<T: DeserializeOwned>(value: &Value) -> Result<T, Error> {
    serde_json::from_value(value.clone()).map_err(|error| Error::Other(format!("{error} in {value}")))
}

fn event(value: &Value) -> Result<Component, Error> {
    Component::from_json(value).ok_or_else(|| Error::Other("not an event".into()))
}

fn events(value: &Value) -> Result<Vec<Component>, Error> {
    value.as_array().into_iter().flatten().map(event).collect()
}

fn name(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_string)
}

pub async fn write(client: &Client, call: &str, input: &Value) -> Result<Value, Error> {
    let text = |field: &str| input[field].as_str().unwrap_or("");
    let calendar = input["calendarID"].as_str().or(input["calendarId"].as_str()).unwrap_or("");
    match call {
        "saveOrganizedEvent" => give(client.save_meeting(&client::SaveMeeting { calendar_id: calendar.into(), event_id: name(&input["eventID"]), events: vec![event(&input["vevent"])?], based_on: input.get("basedOn").map(event).transpose()?.into_iter().collect(), without_refused_guests: input["withoutRefusedGuests"] == true }).await?),
        "saveOrganizedSeries" => give(client.save_meeting(&client::SaveMeeting { calendar_id: calendar.into(), event_id: name(&input["eventID"]), events: events(&input["vevents"])?, based_on: events(&input["basedOn"])?, without_refused_guests: input["withoutRefusedGuests"] == true }).await?),
        "cancelOrganizedEvent" => give(client.cancel_meeting(calendar, text("eventID"), input["notifyAttendees"] == true).await?),
        "answerInvitation" => {
            let aligned: Vec<String> = if input["alignSingleEditIDs"].is_array() { take(&input["alignSingleEditIDs"])? } else { Vec::new() };
            give(client.answer_invitation(calendar, text("eventID"), take(&input["answer"])?, &aligned).await?)
        }
        "removeInvitation" => give(client.remove_invitation(calendar, text("eventID"), input["notifyOrganizer"] == true).await?),
        "sendDeferredEmails" => client.send_deferred_emails().await.map(|(sent, waiting, given_up)| json!({ "sent": sent, "waiting": waiting, "givenUp": given_up })),
        "applyEmailedAnswers" => give(client.apply_emailed_answers(&take(input)?).await?),
        "fileCalendarEmails" => give(client.file_calendar_emails(&take(input)?).await?),
        "syncSeries" => {
            let components = input["components"].as_array().into_iter().flatten().map(|component| Ok(client::SeriesComponent { event_id: name(&component["protonEventId"]), event: event(&component["vevent"])? })).collect::<Result<_, Error>>()?;
            let delete: Vec<String> = if input["deleteEventIds"].is_array() { take(&input["deleteEventIds"])? } else { Vec::new() };
            client.sync_series(calendar, components, &delete).await.map(|ids| json!({ "success": true, "eventIds": ids }))
        }
        "createEvent" => client.create_event(calendar, &take(&input["event"])?).await.map(|id| json!({ "success": true, "id": id })),
        "updateEvent" => client.update_event(calendar, text("eventId"), &take(&input["event"])?).await.map(|()| json!({ "success": true })),
        "deleteEvent" => client.delete_event(calendar, text("eventId")).await.map(|()| json!({ "success": true })),
        "setEventReminders" => client.set_event_reminders(calendar, text("eventId"), &take::<Vec<String>>(&input["alarms"])?).await.map(|changed| json!({ "success": true, "changed": changed })),
        "createCalendar" => client.create_calendar(&take(input)?).await.map(|id| json!({ "id": id })),
        "updateCalendarAppearance" => client.update_calendar(calendar, &take(&input["changes"])?).await.map(|()| Value::Null),
        "deleteCalendar" => client.delete_calendar(calendar).await.map(|()| Value::Null),
        "createVideoConference" => give(client.create_video_conference(input["provider"].as_u64().unwrap_or(0) as u8, text("title"), input["calendarId"].as_str()).await?),
        "renameProtonMeet" => client.rename_meet_room(text("url"), text("title")).await.map(Value::from),
        "deleteProtonMeet" => client.delete_meet_room(text("url")).await.map(Value::from),
        _ => Err(Error::Other(format!("unknown call: {call}"))),
    }
}

