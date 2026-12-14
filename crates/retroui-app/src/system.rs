//! What a program can ask of the desktop, also while nothing is drawn.

use emath::Vec2;
use serde::{Deserialize, Serialize};

use crate::{
    Application, CallError, CallId, Invocation, MAX_MESSAGE, Method, Peer, Reply, Topic, call,
    dialogs::MessageBox,
    request::{Answer, LocalTime, Request},
};

/// The copyright of the desktop and its programs.
const COPYRIGHT: &str = "Copyright © 2026 Markus Mayer";

/// How many messages, calls, dialogs and the like a program may want each time it is called. The
/// desktop ignores the rest.
pub const MAX_EFFECTS: usize = 16;

/// Carries out the requests of a program.
pub trait Host {
    /// Carries out one request. The answer that belongs to each is described at [`Request`].
    /// Requests that make no sense at the moment, like drawing while a dialog is answered, are
    /// ignored and answered by [`Answer::Done`].
    fn call(&mut self, request: Request<'_>) -> Answer;
}

/// Which file to ask the user for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileQuery {
    /// Extension of the file, in lower case and without the dot.
    pub extension: String,
    /// The suggested name if the file is going to be written, or `None` to open an existing one.
    pub save_as: Option<String>,
}

/// Something that happens to windows. Carried out after the program returns.
pub enum Effect {
    /// Open a dialog that blocks this window until it is answered.
    Open(Box<dyn Application>),
    /// Open the dialog that asks for a file.
    AskFile(FileQuery),
    /// Send a message to another window.
    Post {
        /// The receiver.
        to: Peer,
        /// What it is about.
        topic: Topic,
        /// The contents.
        data: Vec<u8>,
    },
    /// Call a method of another window.
    Call {
        /// The receiver.
        to: Peer,
        /// The number that [`Request::ReserveCall`] has given.
        id: CallId,
        /// The name of the method.
        method: String,
        /// The encoded arguments.
        data: Vec<u8>,
    },
    /// Answer a call of another window.
    Respond {
        /// The call.
        id: CallId,
        /// The encoded result.
        data: Result<Vec<u8>, CallError>,
    },
    /// Close this dialog and answer the window that opened it.
    Reply(Reply),
    /// Give this window another size of the client area.
    Resize(Vec2),
    /// Shrink this window to an icon.
    Minimize,
    /// Remove this window without asking.
    Close,
    /// End a worker.
    Kill(Peer),
    /// Open another window that does not block this one, under a number that the program has chosen.
    Launch(u32, Box<dyn Application>),
    /// Close the window with that number without asking.
    Dismiss(u32),
    /// Bring the window with that number to the front.
    Raise(u32),
}

/// The view a program has of the desktop.
pub struct System<'a> {
    /// Carries out the requests.
    host: &'a mut dyn Host,
    /// What to do with the windows, in order.
    effects: Vec<Effect>,
    /// The window that has made this program, if it is a worker.
    parent: Option<Peer>,
}

impl<'a> System<'a> {
    /// Only for those who run programs.
    pub fn new(host: &'a mut dyn Host) -> Self {
        Self {
            host,
            effects: Vec::new(),
            parent: None,
        }
    }

    /// The same for a program that is a worker if it has a `parent`.
    pub(crate) fn with_parent(host: &'a mut dyn Host, parent: Option<Peer>) -> Self {
        Self {
            parent,
            ..Self::new(host)
        }
    }

    /// Only for those who run programs: what is left to do.
    #[must_use]
    pub fn finish(self) -> Vec<Effect> {
        self.effects
    }

    /// Passes a request on.
    pub(crate) fn request(&mut self, request: Request<'_>) -> Answer {
        self.host.call(request)
    }

    /// Opens a dialog that blocks this window. [`Application::on_reply`] gets its answer.
    pub fn open(&mut self, dialog: impl Application + 'static) {
        self.effects.push(Effect::Open(Box::new(dialog)));
    }

    /// Opens another window of this program, which does not block this one. `number` is free to choose,
    /// and is for [`System::dismiss`]. The main window of a program has the number 0.
    ///
    /// Only modules can do this. One of them has at most 32 windows, and others do not open.
    pub fn launch(&mut self, number: u32, window: impl Application + 'static) {
        self.effects.push(Effect::Launch(number, Box::new(window)));
    }

    /// Closes the window with this number without calling [`Application::on_close`]. Does nothing if
    /// there is none.
    pub fn dismiss(&mut self, number: u32) {
        self.effects.push(Effect::Dismiss(number));
    }

    /// Brings the window with this number to the front, see [`System::launch`].
    pub fn raise(&mut self, number: u32) {
        self.effects.push(Effect::Raise(number));
    }

    /// Lets the user choose an existing file. The answer is [`Reply::File`].
    pub fn ask_open(&mut self, extension: &str) {
        self.effects.push(Effect::AskFile(FileQuery {
            extension: extension.into(),
            save_as: None,
        }));
    }

    /// Lets the user choose where to save, and suggests a name. The answer is [`Reply::File`].
    /// Before a file is replaced, the user was asked.
    pub fn ask_save(&mut self, extension: &str, name: &str) {
        self.effects.push(Effect::AskFile(FileQuery {
            extension: extension.into(),
            save_as: Some(name.into()),
        }));
    }

    /// Name and version of the desktop, separated by a space.
    pub fn version(&mut self) -> String {
        match self.request(Request::Version) {
            Answer::Text(Some(version)) => version,
            _ => String::new(),
        }
    }

    /// Shows the name of the program, and the version of the desktop with its copyright.
    pub fn about(&mut self, program: &str) {
        let lines = [program.into(), self.version(), COPYRIGHT.into()];

        self.open(MessageBox::inform(format!("About {program}"), &lines));
    }

    /// All windows that offer a service. Upper and lower case do not matter. While a program starts, it does not find anything yet.
    pub fn find(&mut self, service: &str) -> Vec<Peer> {
        match self.request(Request::Find(service)) {
            Answer::Peers(peers) => peers,
            _ => Vec::new(),
        }
    }

    /// Sends a message, which arrives in the next frame. Messages between two windows keep their
    /// order. They are lost if the receiver is gone, or cannot keep up with them.
    ///
    /// # Errors
    /// Describes the problem if the data is longer than [`MAX_MESSAGE`], or the program has done
    /// [`MAX_EFFECTS`] such things at once.
    pub fn post(
        &mut self,
        to: &Peer,
        topic: Topic,
        data: impl Into<Vec<u8>>,
    ) -> Result<(), String> {
        let data = data.into();
        if data.len() > MAX_MESSAGE {
            return Err("The message is too long.".into());
        }
        if self.is_full() {
            return Err(CallError::Busy.to_string());
        }

        self.effects.push(Effect::Post {
            to: to.clone(),
            topic,
            data,
        });

        Ok(())
    }

    /// Calls a method of another window. The answer arrives at [`Application::on_response`], in a
    /// later frame and with the returned number. There always is one, also if the other window does
    /// not exist or closes.
    ///
    /// # Errors
    /// Nothing was sent, and nothing will arrive:
    ///
    /// - [`CallError::Refused`] if the arguments are longer than [`MAX_MESSAGE`].
    /// - [`CallError::Busy`] if the program waits for 256 answers already, or has done
    ///   [`MAX_EFFECTS`] such things at once. It is always so while a program starts, and in
    ///   workers.
    pub fn call<A: Serialize, R>(
        &mut self,
        to: &Peer,
        method: Method<A, R>,
        arguments: &A,
    ) -> Result<CallId, CallError> {
        let data = call::encode(arguments)
            .ok_or_else(|| CallError::Refused("The message is too long.".into()))?;
        if self.is_full() {
            return Err(CallError::Busy);
        }
        let Answer::Call(Some(id)) = self.request(Request::ReserveCall) else {
            return Err(CallError::Busy);
        };

        self.effects.push(Effect::Call {
            to: to.clone(),
            id,
            method: method.name().into(),
            data,
        });

        Ok(id)
    }

    /// Answers a call that was left open with [`Handled::Later`](crate::Handled::Later). Only the
    /// first answer to a call counts.
    ///
    /// # Errors
    /// [`CallError::Busy`] if the program has done [`MAX_EFFECTS`] such things at once. The call is
    /// still open then.
    pub fn respond<A, R: Serialize>(
        &mut self,
        id: CallId,
        method: Method<A, R>,
        result: Result<&R, CallError>,
    ) -> Result<(), CallError> {
        if self.is_full() {
            return Err(CallError::Busy);
        }

        let data = match result {
            Ok(result) => method.answer(result).into_result(),
            Err(error) => Some(Err(error)),
        };
        self.effects
            .extend(data.map(|data| Effect::Respond { id, data }));

        Ok(())
    }

    /// Whether the desktop would ignore another effect.
    const fn is_full(&self) -> bool {
        self.effects.len() >= MAX_EFFECTS
    }

    /// Starts a worker: a second copy of this program without a window, which computes in the
    /// background, on another processor core if there is one.
    ///
    /// The copy starts from the beginning and shares no memory with this one. Give it work with
    /// [`System::call`] or [`System::post`], which arrives at [`Application::on_call`] or
    /// [`Application::on_message`] of the copy, one after the other. There it can do nothing but
    /// compute, answer, send messages to this window, and end itself with [`System::close`]. It also
    /// ends together with this window.
    ///
    /// Returns `None` if there are no workers, which is always so for programs that are not
    /// modules, and while a program starts. If the worker cannot start or crashes, its calls
    /// fail, and [`Application::on_disconnect`] tells. So be prepared to do without.
    pub fn fork(&mut self) -> Option<Peer> {
        match self.request(Request::Fork) {
            Answer::Peers(peers) => peers.into_iter().next(),
            _ => None,
        }
    }

    /// The window that has made this program with [`System::fork`], or `None` if this is no worker.
    /// It is known from the start, so a worker can do without what only a window needs:
    ///
    /// ```
    /// use retroui_app::System;
    ///
    /// /// The best results, which only the window shows.
    /// fn scores(system: &mut System) -> Option<String> {
    ///     match system.parent() {
    ///         Some(_) => None,
    ///         None => system.read_file("chess.ini").ok().flatten(),
    ///     }
    /// }
    /// ```
    #[must_use]
    pub fn parent(&self) -> Option<Peer> {
        self.parent.clone()
    }

    /// Ends a worker of this window at once, whatever it is doing. Answers that are on their way may
    /// still arrive.
    pub fn kill(&mut self, worker: Peer) {
        self.effects.push(Effect::Kill(worker));
    }

    /// Closes this dialog and answers the window that opened it.
    pub fn reply(&mut self, reply: Reply) {
        self.effects.push(Effect::Reply(reply));
    }

    /// Gives the window another size of the client area.
    pub fn resize(&mut self, client: Vec2) {
        self.effects.push(Effect::Resize(client));
    }

    /// Shrinks the window to an icon.
    pub fn minimize(&mut self) {
        self.effects.push(Effect::Minimize);
    }

    /// Closes the window without calling [`Application::on_close`].
    pub fn close(&mut self) {
        self.effects.push(Effect::Close);
    }

    /// Draws the window again after some seconds, or earlier if something happens.
    pub fn repaint_after(&mut self, seconds: f32) {
        self.request(Request::RepaintAfter(seconds));
    }

    /// Puts a text on the clipboard.
    pub fn copy(&mut self, text: &str) {
        self.request(Request::Copy(text));
    }

    /// Plays a sound once, instead of the one that any program plays at the moment. Without samples, that
    /// one only stops. Nobody learns whether there is something to hear it with.
    ///
    /// `samples` is a single channel with `rate` samples per second, where 128 is silence. Nothing
    /// happens if `rate` is not one of [`SOUND_RATES`](crate::request::SOUND_RATES), or there are more than
    /// [`MAX_SOUND`](crate::request::MAX_SOUND) samples.
    pub fn play(&mut self, rate: u32, samples: &[u8]) {
        self.request(Request::Play { rate, samples });
    }

    /// Date and time where the user is.
    pub fn time(&mut self) -> LocalTime {
        match self.request(Request::Time) {
            Answer::Time(time) => time,
            _ => LocalTime::default(),
        }
    }

    /// Width of a text in pixels. Its height is [`TEXT_HEIGHT`](crate::TEXT_HEIGHT). It is 0 unless
    /// this happens while a window is drawn.
    pub fn text_width(&mut self, text: &str) -> f32 {
        match self.request(Request::MeasureText(text)) {
            Answer::Width(width) => width,
            _ => 0.0,
        }
    }

    /// A number that is different every time, for [`Random::new`](crate::Random::new).
    pub fn seed(&mut self) -> u64 {
        match self.request(Request::Seed) {
            Answer::Seed(seed) => seed,
            _ => 0,
        }
    }

    /// The data that was added to the module with [`attach`](crate::abi::attach). `None` if there is
    /// none, it is larger than 1 MiB, or the program is no module. It is there from the start.
    pub fn resource(&mut self) -> Option<Vec<u8>> {
        match self.request(Request::Resource) {
            Answer::Resource(data) => data,
            _ => None,
        }
    }

    /// All files with the given extension, sorted by name.
    ///
    /// Programs that are loaded from a file only see, read and write files that are named like
    /// themselves, as `chess.ini` is for `chess.wasm`, and those the user chose in a dialog.
    ///
    /// # Errors
    /// Describes the problem if the storage cannot be read.
    pub fn list_files(&mut self, extension: &str) -> Result<Vec<String>, String> {
        match self.request(Request::ListFiles(extension)) {
            Answer::Files(files) => files,
            _ => Err(unavailable()),
        }
    }

    /// The contents of a file, or `None` if there is no such file.
    ///
    /// # Errors
    /// Describes the problem if the file exists but cannot be read as text.
    pub fn read_file(&mut self, name: &str) -> Result<Option<String>, String> {
        match self.request(Request::ReadFile(name)) {
            Answer::File(file) => file,
            _ => Err(unavailable()),
        }
    }

    /// Deletes a file. Does nothing if there is none.
    ///
    /// # Errors
    /// Describes the problem if there is no permission.
    pub fn remove_file(&mut self, name: &str) -> Result<(), String> {
        match self.request(Request::RemoveFile(name)) {
            Answer::Written(result) => result,
            _ => Err(unavailable()),
        }
    }

    /// Creates or replaces a file. See [`files`](crate::files) for what names are allowed.
    ///
    /// All files that are named like a loaded program may take 1 MiB together.
    ///
    /// # Errors
    /// Describes the problem if there is no room or no permission. The old contents are kept
    /// then.
    pub fn write_file(&mut self, name: &str, text: &str) -> Result<(), String> {
        match self.request(Request::WriteFile { name, text }) {
            Answer::Written(result) => result,
            _ => Err(unavailable()),
        }
    }
}

/// Only for those who run programs: lets a program answer a call. Returns the answer, unless it
/// follows later.
pub fn invoke(
    program: &mut (impl Application + ?Sized),
    call: Invocation,
    system: &mut System,
) -> Option<Effect> {
    let id = call.id;
    let data = program.on_call(call, system).into_result()?;

    Some(Effect::Respond { id, data })
}

/// The problem if the host has no files at all.
fn unavailable() -> String {
    "There is no storage.".into()
}
