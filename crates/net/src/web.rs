//! A direct connection in a browser, through its own `RTCPeerConnection`.
//!
//! The browser's objects may not leave the thread that made them, but the game
//! should be free to keep a link anywhere. So [`Peer`] is only a number, and
//! what it stands for lives in a table of this thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use js_sys::{Array, ArrayBuffer, Function, Promise, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    MessageEvent, RtcConfiguration, RtcDataChannel, RtcDataChannelInit, RtcDataChannelType,
    RtcIceCandidateInit, RtcIceGatheringState, RtcIceServer, RtcPeerConnection,
    RtcPeerConnectionState, RtcSdpType, RtcSessionDescriptionInit,
};

use crate::code::{Card, Kind, Place};
use crate::{
    BYE, CHANNEL, CHANNEL_NAME, GATHERING_REST, Reason, Role, Setup, State, View, message, sdp,
};

/// How often a connection looks at the clock.
const TICK: Duration = Duration::from_millis(250);

/// A browser stops trying an address after some fifteen seconds. It starts
/// anew when told the address again, which also keeps the guest's router ready
/// to let the host in.
const KNOCKING: Duration = Duration::from_secs(10);

/// How long the last packets may take to arrive after the link was dropped.
const FAREWELL: Duration = Duration::from_millis(500);

const PAGE_LEFT: &str = "pagehide";

thread_local! {
    static CONNECTIONS: RefCell<HashMap<u32, Rc<Connection>>> = RefCell::default();
    static NEXT: Cell<u32> = const { Cell::new(0) };
}

pub struct Peer(u32);

type Handler = Closure<dyn FnMut(JsValue)>;

struct Connection {
    role: Role,
    setup: Setup,
    view: RefCell<View>,
    inner: RtcPeerConnection,
    channel: RtcDataChannel,
    /// The other side, from its code.
    other: RefCell<Option<Card>>,
    clock: RefCell<Clock>,
    /// The browser calls these; they have to live as long as it may.
    handlers: RefCell<Vec<Handler>>,
    timer: Cell<Option<i32>>,
    /// Called when the player closes the page or leaves it.
    page_left: RefCell<Option<Function>>,
}

struct Clock {
    /// When the code goes out with what is known by then.
    card_due: Duration,
    deadline: Option<(Duration, Reason)>,
    next_knock: Duration,
    knocks: u32,
    /// Since when the browser has not heard from the other side.
    quiet_since: Option<Duration>,
}

impl Peer {
    pub fn host(setup: Setup) -> Peer {
        Self::start(Role::Host, setup, None)
    }

    pub fn join(setup: Setup, host: Card) -> Peer {
        Self::start(Role::Guest, setup, Some(host))
    }

    fn start(role: Role, setup: Setup, other: Option<Card>) -> Peer {
        let key = NEXT.replace(NEXT.get().wrapping_add(1));
        if let Ok(connection) = Connection::open(role, setup, other) {
            CONNECTIONS.with_borrow_mut(|all| all.insert(key, connection));
        }
        Peer(key)
    }

    fn connection(&self) -> Option<Rc<Connection>> {
        CONNECTIONS.with_borrow(|all| all.get(&self.0).cloned())
    }

    pub fn state(&self) -> State {
        self.connection()
            .map_or(State::Closed(Reason::Unavailable), |it| it.state())
    }

    pub fn card(&self) -> Option<(Kind, Card)> {
        let connection = self.connection()?;
        let card = connection.view.borrow().card.clone()?;
        Some((connection.role.kind(), card))
    }

    pub fn accept(&self, card: Card) {
        if let Some(connection) = self.connection() {
            connection.accept(card);
        }
    }

    pub fn send(&self, packet: &[u8]) {
        let Some(connection) = self.connection() else {
            return;
        };
        if connection.state() != State::Open {
            return;
        }
        let sent = message(packet).map(|it| connection.channel.send_with_u8_array(&it));
        if !matches!(sent, Some(Ok(()))) {
            connection.leave(Reason::Broken);
        }
    }

    pub fn receive(&self) -> Option<Vec<u8>> {
        self.connection()?.view.borrow_mut().take()
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        // The table may be gone already when the page closes.
        let connection = CONNECTIONS.try_with(|all| all.borrow_mut().remove(&self.0));
        if let Ok(Some(connection)) = connection {
            connection.leave(Reason::Left);
        }
    }
}

impl Connection {
    fn open(role: Role, setup: Setup, other: Option<Card>) -> Result<Rc<Connection>, JsValue> {
        let configuration = RtcConfiguration::new();
        if !setup.servers.is_empty() {
            let urls: Array = setup
                .servers
                .iter()
                .map(|server| JsValue::from(format!("stun:{server}")))
                .collect();
            let server = RtcIceServer::new();
            server.set_urls(&urls);
            configuration.set_ice_servers(&Array::of1(&server));
        }
        let inner = RtcPeerConnection::new_with_configuration(&configuration)?;

        let agreed = RtcDataChannelInit::new();
        agreed.set_negotiated(true);
        agreed.set_id(CHANNEL);
        agreed.set_ordered(true);
        let channel = inner.create_data_channel_with_data_channel_dict(CHANNEL_NAME, &agreed);
        channel.set_binary_type(RtcDataChannelType::Arraybuffer);

        let connection = Rc::new(Connection {
            role,
            view: RefCell::new(View::new()),
            inner,
            channel,
            other: RefCell::new(other),
            clock: RefCell::new(Clock {
                card_due: now() + setup.gathering,
                deadline: None,
                next_knock: Duration::ZERO,
                knocks: 0,
                quiet_since: None,
            }),
            setup,
            handlers: RefCell::default(),
            timer: Cell::new(None),
            page_left: RefCell::default(),
        });
        connection.listen()?;

        let task = Rc::clone(&connection);
        spawn_local(async move {
            if task.describe_ourselves().await.is_err() {
                task.finish(Reason::Unavailable);
            }
        });
        Ok(connection)
    }

    fn listen(self: &Rc<Self>) -> Result<(), JsValue> {
        self.inner
            .set_onicegatheringstatechange(Some(&self.handler(|it, _| it.finish_card(now()))));
        self.channel
            .set_onopen(Some(&self.handler(|it, _| it.opened())));
        self.channel
            .set_onclose(Some(&self.handler(|it, _| it.finish(Reason::Left))));
        self.channel
            .set_onmessage(Some(&self.handler(|it, event| it.arrived(&event))));
        let tick = self.handler(|it, _| it.tick(now()));
        let timer = window()?.set_interval_with_callback_and_timeout_and_arguments_0(
            &tick,
            TICK.as_millis() as i32,
        )?;
        self.timer.set(Some(timer));
        let page_left = self.handler(|it, _| it.finish(Reason::Left));
        window()?.add_event_listener_with_callback(PAGE_LEFT, &page_left)?;
        self.page_left.replace(Some(page_left));
        Ok(())
    }

    /// A function for the browser to call. It does not keep the connection.
    fn handler(self: &Rc<Self>, act: impl Fn(&Connection, JsValue) + 'static) -> Function {
        let connection = Rc::downgrade(self);
        let closure = Handler::new(move |event| {
            if let Some(connection) = connection.upgrade() {
                act(&connection, event);
            }
        });
        let function = closure.as_ref().unchecked_ref::<Function>().clone();
        self.handlers.borrow_mut().push(closure);
        function
    }

    fn state(&self) -> State {
        self.view.borrow().state
    }

    async fn describe_ourselves(&self) -> Result<(), JsValue> {
        let host = self.other.borrow().clone();
        let own = match host {
            None => self.inner.create_offer(),
            Some(host) => {
                self.describe_other(&host).await?;
                self.inner.create_answer()
            }
        };
        let own = JsFuture::from(own).await?;
        // It starts looking for our addresses, and for the host if we know it.
        JsFuture::from(self.inner.set_local_description(own.unchecked_ref())).await?;
        Ok(())
    }

    async fn describe_other(&self, card: &Card) -> Result<(), JsValue> {
        let (role, kind) = match self.role {
            Role::Host => (Role::Guest, RtcSdpType::Answer),
            Role::Guest => (Role::Host, RtcSdpType::Offer),
        };
        let description = RtcSessionDescriptionInit::new(kind);
        description.set_sdp(&sdp::describe(card, role));
        JsFuture::from(self.inner.set_remote_description(&description)).await?;
        Ok(())
    }

    /// Makes our card once our addresses are known, or time is up.
    fn finish_card(&self, now: Duration) {
        if self.state() != State::Preparing {
            return;
        }
        let Some(description) = self.inner.local_description() else {
            return;
        };
        let card = sdp::read(&description.sdp());
        let mut clock = self.clock.borrow_mut();
        let is_public = |place: &Place| matches!(place, Place::Public(at) if at.is_ipv4());
        if card.iter().any(|card| card.places.iter().any(is_public)) {
            clock.card_due = clock.card_due.min(now + GATHERING_REST);
        }
        let is_complete = self.inner.ice_gathering_state() == RtcIceGatheringState::Complete;
        if !is_complete && now < clock.card_due {
            return;
        }
        if card.is_none() {
            drop(clock);
            self.finish(Reason::Unavailable);
            return;
        }
        if self.role == Role::Guest {
            self.set_out(&mut clock, now);
        }
        let mut view = self.view.borrow_mut();
        view.card = card;
        view.state = self.role.prepared();
    }

    fn accept(self: &Rc<Self>, card: Card) {
        self.view.borrow_mut().state = State::Connecting;
        self.set_out(&mut self.clock.borrow_mut(), now());
        self.other.replace(Some(card.clone()));
        let task = Rc::clone(self);
        spawn_local(async move {
            if task.describe_other(&card).await.is_err() {
                task.finish(Reason::Broken);
            }
        });
    }

    /// Limits the time for reaching the other side.
    fn set_out(&self, clock: &mut Clock, now: Duration) {
        let (patience, reason) = self.role.patience(&self.setup);
        clock.deadline = Some((now + patience, reason));
        clock.next_knock = now + KNOCKING;
    }

    fn tick(&self, now: Duration) {
        self.finish_card(now);
        match self.state() {
            State::Connecting => {
                let mut clock = self.clock.borrow_mut();
                if let Some((_, reason)) = clock.deadline.filter(|(at, _)| now >= *at) {
                    drop(clock);
                    self.finish(reason);
                } else if now >= clock.next_knock {
                    clock.next_knock = now + KNOCKING;
                    clock.knocks += 1;
                    self.knock_again(clock.knocks);
                }
            }
            State::Open => {
                let state = self.inner.connection_state();
                let quiet = &mut self.clock.borrow_mut().quiet_since;
                if state == RtcPeerConnectionState::Connected {
                    *quiet = None;
                    return;
                }
                let since = *quiet.get_or_insert(now);
                if now - since >= self.setup.silence {
                    self.finish(Reason::Lost);
                }
            }
            _ => {}
        }
    }

    fn knock_again(&self, round: u32) {
        let Some(other) = &*self.other.borrow() else {
            return;
        };
        for line in sdp::candidates(other, round) {
            let candidate = RtcIceCandidateInit::new(&line);
            candidate.set_sdp_mid(Some("0"));
            let added: Promise = self
                .inner
                .add_ice_candidate_with_opt_rtc_ice_candidate_init(Some(&candidate));
            // An address the browser does not like is no reason to stop, but
            // without a listener it would complain in the console.
            spawn_local(async { drop(JsFuture::from(added).await) });
        }
    }

    fn opened(&self) {
        let mut view = self.view.borrow_mut();
        if !view.is_closed() {
            view.state = State::Open;
        }
    }

    fn arrived(&self, event: &JsValue) {
        let data = event.unchecked_ref::<MessageEvent>().data();
        let Ok(buffer) = data.dyn_into::<ArrayBuffer>() else {
            return;
        };
        let mut view = self.view.borrow_mut();
        view.arrived(&Uint8Array::new(&buffer).to_vec());
        if let State::Closed(reason) = view.state {
            drop(view);
            self.finish(reason);
        }
    }

    /// Ends the connection for a reason of our own: the other side hears of it.
    fn leave(self: &Rc<Self>, reason: Reason) {
        if self.state() != State::Open {
            self.finish(reason);
            return;
        }
        self.view.borrow_mut().close(reason);
        let _ = self.channel.send_with_u8_array(&[BYE]);
        // Closing at once would throw away what is still on its way.
        let connection = Rc::clone(self);
        let last = Closure::once_into_js(move || connection.finish(reason));
        let _ = window().and_then(|window| {
            window.set_timeout_with_callback_and_timeout_and_arguments_0(
                last.unchecked_ref(),
                FAREWELL.as_millis() as i32,
            )
        });
    }

    /// Ends the connection here and now.
    fn finish(&self, reason: Reason) {
        self.view.borrow_mut().close(reason);
        if let Ok(window) = window() {
            if let Some(timer) = self.timer.take() {
                window.clear_interval_with_handle(timer);
            }
            if let Some(page_left) = self.page_left.take() {
                let _ = window.remove_event_listener_with_callback(PAGE_LEFT, &page_left);
            }
        }
        self.inner.set_onicegatheringstatechange(None);
        self.channel.set_onopen(None);
        self.channel.set_onclose(None);
        self.channel.set_onmessage(None);
        self.inner.close();
    }
}

fn window() -> Result<web_sys::Window, JsValue> {
    web_sys::window().ok_or(JsValue::NULL)
}

/// Time since the page was opened.
fn now() -> Duration {
    let clock = window().ok().and_then(|window| window.performance());
    Duration::from_secs_f64(clock.map_or(0.0, |clock| clock.now().max(0.0)) / 1000.0)
}
