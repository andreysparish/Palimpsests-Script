//! How an actor's requests reach the kernel: frames on a byte stream.
//!
//! An actor never names itself. Each actor has a channel of its own, and
//! the kernel knows who is calling by which channel the request came in
//! on. That is what turns "callers name themselves" into "the caller is
//! who the channel belongs to".
//!
//! A frame is a length, four bytes little-endian, and then that many bytes
//! of JSON. A request is one table:
//!
//! ```text
//! {"id": 7, "op": "send", "to": "worker", "schema": "task/1", "body": {...}}
//! ```
//!
//! and the answer carries the same `id`:
//!
//! ```text
//! {"id": 7, "r": "ok", "v": null}      {"id": 7, "r": "denied"}
//! ```
//!
//! `r` is `ok`, or the fixed name of what the call failed with. The calls an
//! actor has are `send`, `recv`, `board_patch`, `board_read`, `tool_call`,
//! `tool_result`, `request_stop`, `signal`, `step` and `search`, and where the
//! run keeps things, `put`, `drop` and `file_out`. There is no call here for
//! anything an operator does.
//!
//! `put` has the kernel keep a thing: `{"op": "put", "name": "page.png",
//! "type": "image/png"}` names a file the actor wrote into its `out`
//! directory and says what it is. The answer's value is the thing's digest
//! and its size, and the actor holds it. `drop` gives a thing up by its
//! digest. `file_out` has a thing the actor holds written out of the run as
//! a file: `{"op": "file_out", "name": "report.md", "digest": "..."}`, and
//! the answer says the name it was written under (`{"as": "report.md"}`),
//! or, where its rule holds it for an operator, the number it waits
//! under (`{"held": 7}`): nothing is written then until an operator lets
//! it go. The bytes never come through here: see `store`.
//!
//! `search` asks what the run keeps to be read: `{"op": "search",
//! "collection": "laws", "query": "..."}`. The answer is `{"digest": "...",
//! "passages": [{"doc": "...", "at": 0, "text": "..."}]}`: the passages
//! found, each with the digest of the file it is from and the byte it
//! begins at, and the digest the kernel recorded them under. From the
//! question on, the actor carries what the rule that let it ask says.
//!
//! `step` is how an actor whose work comes in small steps (a language
//! model's tokens) asks before each one whether it may go on. It is
//! answered `ok` and leaves nothing on the record, or `not_running` once
//! the actor has been paused or stopped: an actor that asks before every
//! token is stopped between two tokens.
//!
//! A message carries the labels the kernel gives it; an actor cannot add
//! its own. (A label is what stops an actor that has read outside data from
//! calling tools or having others stopped; one actor must not be able to
//! put that on another.)
//!
//! A request that is not a table of plain data, names no such call, or has
//! a key the call does not take, is answered with `error` and put on the
//! record as a denial against the actor whose channel it came in on.

use std::io::{self, Read, Write};

use serde_json::{json, Map, Value};

use crate::canon;
use crate::error::Error;
use crate::journal::Journal;
use crate::kernel::Kernel;
use crate::model::Message;
use crate::policy::StopLevel;
use crate::shelf::Shelf;
use crate::store::{Taken, Things};

/// The largest request an actor may send.
pub const MAX_REQUEST: usize = 256 << 10;
/// The largest answer the kernel gives. An answer can carry what a request
/// brought in — a message's body, a value from the board — with a little
/// around it, so it has room for the largest request several times over.
pub const MAX_ANSWER: usize = 1 << 20;
const _: () = assert!(MAX_ANSWER >= 2 * MAX_REQUEST);

/// Write one frame of at most `limit` bytes.
pub fn write_frame(writer: &mut impl Write, bytes: &[u8], limit: usize) -> io::Result<()> {
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|_| bytes.len() <= limit);
    let length =
        length.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(bytes)?;
    writer.flush()
}

/// Read one frame of at most `limit` bytes. `None` when the stream ends
/// between frames; an error when it ends inside one, or a frame says it is
/// larger than the limit. A frame that says so is not read.
pub fn read_frame(reader: &mut impl Read, limit: usize) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0; 4];
    let mut have = 0;
    while have < 4 {
        match reader.read(&mut length[have..]) {
            Ok(0) if have == 0 => return Ok(None),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => have += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

/// The keys a call takes besides `id` and `op`: those it must have, then those it may.
fn keys(call: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match call {
        "send" => (&["to", "schema", "body"], &[]),
        "recv" => (&[], &[]),
        "board_patch" => (&["area", "patch"], &[]),
        "board_read" => (&["area"], &["key"]),
        "tool_call" => (&["tool", "args"], &[]),
        "search" => (&["collection", "query"], &[]),
        "tool_result" => (&["call", "result"], &[]),
        "request_stop" => (&["target", "level"], &["why"]),
        "signal" => (&["signal"], &["detail"]),
        "step" => (&[], &[]),
        "put" => (&["name", "type"], &[]),
        "drop" => (&["digest"], &[]),
        "file_out" => (&["name", "digest"], &[]),
        _ => return None,
    })
}

/// A whole number from zero up that fits 64 bits, written as one.
fn id_of(value: &Value) -> Option<i64> {
    value.as_i64().filter(|id| *id >= 0)
}

struct Request<'a>(&'a Map<String, Value>);

impl<'a> Request<'a> {
    fn text(&self, key: &str) -> Option<&'a str> {
        self.0.get(key).and_then(Value::as_str)
    }

    fn text_or(&self, key: &str, default: &'a str) -> Option<&'a str> {
        match self.0.get(key) {
            None => Some(default),
            Some(value) => value.as_str(),
        }
    }

    fn table(&self, key: &str) -> Option<&'a Map<String, Value>> {
        self.0.get(key).and_then(Value::as_object)
    }
}

/// Make the call a request asks for, as the actor the channel belongs to.
/// `None` if the request is not written the way its call is written.
fn call<J: Journal>(
    kernel: &mut Kernel<J>,
    things: Option<(&Things, &mut dyn FnMut())>,
    shelf: Option<(&Shelf, &mut dyn FnMut())>,
    actor: &str,
    request: &Map<String, Value>,
) -> Option<Result<Value, Error>> {
    let name = request.get("op")?.as_str()?;
    let (needed, optional) = keys(name)?;
    let known = |key: &String| {
        key == "id"
            || key == "op"
            || needed.contains(&key.as_str())
            || optional.contains(&key.as_str())
    };
    if !request.keys().all(known) || !needed.iter().all(|key| request.contains_key(*key)) {
        return None;
    }
    let done = |_: ()| Value::Null;
    let r = Request(request);
    Some(match name {
        "send" => {
            let message = Message {
                sender: actor.to_string(),
                to: r.text("to")?.to_string(),
                schema: r.text("schema")?.to_string(),
                body: r.table("body")?.clone(),
                // An actor does not label its own messages: the kernel does, from what the actor has read.
                labels: Default::default(),
            };
            kernel.send(message).map(|hold| json!(hold))
        }
        "recv" => {
            // What the next message names is put where the actor reads it
            // before the kernel is asked. If it cannot be, the kernel finds
            // it missing and hands nothing over.
            if let Some((things, beat)) = things {
                for digest in kernel.next_things(actor) {
                    if things.give(actor, &digest, beat).is_err() {
                        break;
                    }
                }
            }
            kernel.recv(actor)
        }
        .map(|message| match message {
            None => Value::Null,
            Some(message) => json!({"from": message.sender, "schema": message.schema, "body": message.body, "labels": message.labels}),
        }),
        "board_patch" => kernel.board_patch(actor, r.text("area")?, r.table("patch")?.clone()).map(done),
        "board_read" => kernel
            .board_read(actor, r.text("area")?, r.text_or("key", "value")?)
            .map(|entry| json!(entry.map(|(value, age)| json!([value, age])))),
        "tool_call" => kernel.tool_call(actor, r.text("tool")?, r.table("args")?).map(|call| json!(call)),
        "tool_result" => kernel.tool_result(actor, id_of(request.get("call")?)?, request.get("result")?).map(done),
        "request_stop" => kernel
            .request_stop(actor, r.text("target")?, StopLevel::parse(r.text("level")?)?, r.text_or("why", "")?)
            .map(|stopped| json!(stopped)),
        "signal" => kernel.signal(actor, r.text("signal")?, r.text_or("detail", "")?).map(done),
        "step" => kernel.step(actor).map(done),
        "search" => search(kernel, shelf, actor, r.text("collection")?, r.text("query")?),
        // A run that keeps no things has no such calls.
        "put" => {
            let (things, beat) = things?;
            put(kernel, things, beat, actor, r.text("name")?, r.text("type")?)
        }
        // The bytes are written out by whoever keeps the run's things: the kernel asks it to.
        "file_out" => {
            let (name, digest) = (r.text("name")?, r.text("digest")?);
            // The long part first, while the kernel can say that it is alive: a copy of
            // the thing is made ready, if as things stand it may leave. Whether it does
            // is the kernel's to say, and what was made ready for nothing is given up.
            let store = things.map(|(things, beat)| {
                if kernel.may_emit(actor, name, digest) {
                    let _ = things.ready(digest, beat);
                }
                things
            });
            let written = kernel.emit(actor, name, digest);
            if let (Err(_), Some(things)) = (&written, store) {
                things.unready(digest);
            }
            written.map(|left| match left {
                crate::kernel::files::Left::As(written) => json!({"as": written}),
                // Not written: it waits for an operator, under this number.
                crate::kernel::files::Left::Held(hold) => json!({"held": hold}),
            })
        }
        "drop" => {
            let (things, _) = things?;
            let digest = r.text("digest")?;
            kernel
                .drop_thing(actor, digest)
                .map(|()| things.drop_from(actor, digest))
                .map(done)
        }
        _ => return None,
    })
}

/// Answer an actor's question from what the run keeps to be read.
///
/// The kernel is asked first: it says whether this actor may search this
/// collection, records the question, and marks the actor. Then the search
/// is made, and the kernel is told what was found before the actor is: the
/// actor is given what the kernel recorded, under the digest it recorded
/// it by, and nothing if it could not be recorded. A search that cannot be
/// made is recorded as that.
fn search<J: Journal>(
    kernel: &mut Kernel<J>,
    shelf: Option<(&Shelf, &mut dyn FnMut())>,
    actor: &str,
    collection: &str,
    query: &str,
) -> Result<Value, Error> {
    let ask = kernel.search(actor, collection, query)?;
    let most = kernel.asked_most(ask).unwrap_or(0);
    let found = match shelf {
        Some((shelf, beat)) => {
            let found = shelf.search(collection, query, usize::try_from(most).unwrap_or(0), beat);
            // Said once more before what is found is recorded and kept.
            beat();
            found
        }
        None => Err("the run keeps nothing to be read".into()),
    };
    // A question the kernel let through is not left open, whatever became of it.
    let failed =
        |kernel: &mut Kernel<J>, why: &str, error: Error| match kernel.search_fail(ask, why) {
            // A journal that cannot be written says so itself.
            Err(down @ Error::JournalUnavailable(_)) => down,
            _ => error,
        };
    let passages = match found {
        Ok(passages) => passages,
        Err(why) => return Err(failed(kernel, &why, Error::Script(why.clone()))),
    };
    match kernel.search_answer(ask, &passages) {
        Ok(digest) => Ok(json!({"digest": digest, "passages": passages})),
        // Not an answer as one is written: this program's fault, recorded as a search not made.
        Err(error @ Error::Script(_)) => Err(failed(kernel, "the search could not be made", error)),
        // The one who asked is gone, which is recorded, or the journal cannot be written.
        Err(error) => Err(error),
    }
}

/// Read the file an actor named into the store and have the kernel know it.
///
/// The kernel is asked first: it counts the asking, and says how much may
/// be read for this actor and this kind. No file is read for an actor that
/// is not running or has no rule for the kind. Then at most that much is
/// read, and the kernel is given what was measured.
fn put<J: Journal>(
    kernel: &mut Kernel<J>,
    things: &Things,
    beat: &mut dyn FnMut(),
    actor: &str,
    name: &str,
    kind: &str,
) -> Result<Value, Error> {
    let limit = kernel.ask_put(actor, kind)?;
    let taken = things
        .take(actor, name, u64::try_from(limit).unwrap_or(0), beat)
        .map_err(|why| {
            // The store failing is not the actor's doing, and is said on the record all the same.
            match kernel.refuse_thing(actor, "the store could not keep it") {
                Error::Denied { .. } => Error::Script(why),
                other => other,
            }
        })?;
    let (digest, size, new) = match taken {
        Taken::Kept { digest, size, new } => (digest, size, new),
        Taken::BadName => return Err(kernel.refuse_thing(actor, "not named as one file is")),
        Taken::NotAFile => {
            return Err(kernel.refuse_thing(actor, "nothing that is a file stands under the name"))
        }
        Taken::TooLarge => return Err(kernel.refuse_thing(actor, "larger than its rule allows")),
    };
    match kernel.kept(
        actor,
        &digest,
        kind,
        i64::try_from(size).unwrap_or(i64::MAX),
    ) {
        Ok(()) => {
            things.taken(actor, name);
            Ok(json!({"digest": digest, "size": size}))
        }
        Err(error) => {
            // Read into the store and then not allowed: if nobody holds it, it is not left there.
            if new && !kernel.held(&digest) {
                things.forget(&digest);
            }
            Err(error)
        }
    }
}

/// Answer one request frame from the actor a channel belongs to.
///
/// Always gives an answer frame. The actor's name comes from the caller of
/// this function, who knows which channel the frame arrived on; nothing in
/// the frame can change it.
pub fn serve<J: Journal>(kernel: &mut Kernel<J>, actor: &str, frame: &[u8]) -> Vec<u8> {
    serve_with(kernel, None, None, actor, frame)
}

/// As `serve`, in a run that keeps things: with where they are kept, and
/// what to call while a long file is read so that it does not look like
/// silence; and in a run that keeps texts to be read, with those.
pub fn serve_with<J: Journal>(
    kernel: &mut Kernel<J>,
    things: Option<(&Things, &mut dyn FnMut())>,
    shelf: Option<(&Shelf, &mut dyn FnMut())>,
    actor: &str,
    frame: &[u8],
) -> Vec<u8> {
    let request = match serde_json::from_slice::<Value>(frame) {
        Ok(Value::Object(request)) if canon::is_plain_table(&request) => Some(request),
        _ => None,
    };
    let id = request
        .as_ref()
        .and_then(|request| request.get("id"))
        .and_then(id_of);
    let outcome = match request
        .as_ref()
        .filter(|_| id.is_some())
        .and_then(|request| call(kernel, things, shelf, actor, request))
    {
        Some(outcome) => outcome,
        None => Err(match kernel.refuse_call(actor) {
            // The refusal is on the record; to the actor it is a request it wrote wrongly.
            Error::Denied { .. } => Error::Script("request is not well written".into()),
            other => other,
        }),
    };
    let answer = match outcome {
        Ok(value) => json!({"id": id, "r": "ok", "v": value}),
        Err(error) => json!({"id": id, "r": error.name()}),
    };
    canon::canonical(&answer).into_bytes()
}
