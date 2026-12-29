//! All player-facing text, Russian and English.

use bevy::prelude::*;
use dryline_net::CodeError;
use dryline_sim::{Difficulty, Faction, Kind, PlaceError, StructureKind, UnitKind};

use crate::orders::OrderKind;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Ru,
    En,
}

impl Lang {
    pub fn pick(self, ru: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Ru => ru,
            Lang::En => en,
        }
    }

    pub fn other(self) -> Self {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }

    /// What the page's address asks for, as in `?lang=en`; a PC has none.
    pub fn at_start() -> Self {
        #[cfg(target_arch = "wasm32")]
        let query = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        #[cfg(not(target_arch = "wasm32"))]
        let query = String::new();
        Self::asked_for(&query).unwrap_or_default()
    }

    /// The language in the query part of an address, if it names one of ours.
    pub fn asked_for(query: &str) -> Option<Self> {
        let mut parts = query.trim_start_matches('?').split('&');
        match parts.find_map(|part| part.strip_prefix("lang="))? {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

macro_rules! strings {
    ($($name:ident: $ru:literal, $en:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum S { $($name),* }

        pub fn tr(lang: Lang, s: S) -> &'static str {
            match s { $(S::$name => lang.pick($ru, $en)),* }
        }
    };
}

strings! {
    Title: "СУХОЙ ФРОНТ", "DRYLINE";
    Tagline: "Гроза плавит песок в стекло. Заберите его первыми.", "Storms fuse the sand into glass. Take it first.";
    Goal: "Цель: уничтожить все постройки противника", "Goal: destroy every enemy structure";
    ChooseFaction: "ВАША СТОРОНА", "YOUR SIDE";
    Opponent: "Противник", "Opponent";
    Level: "Сложность", "Difficulty";
    MapSeed: "Номер карты", "Map seed";
    Random: "Случайная", "Random";
    Start: "НАЧАТЬ", "START";
    Resume: "Продолжить", "Resume";
    Restart: "Заново", "Restart";
    Rematch: "Реванш", "Rematch";
    MainMenu: "В главное меню", "Main menu";
    Paused: "ПАУЗА", "PAUSED";
    Victory: "ПОБЕДА", "VICTORY";
    Defeat: "ПОРАЖЕНИЕ", "DEFEAT";
    VictoryText: "Фронт ваш. Противнику нечем строить.", "The front is yours. The enemy has nothing left to build with.";
    DefeatText: "Последняя ваша постройка разрушена.", "Your last structure has fallen.";
    MatchTime: "Время матча", "Match time";
    Language: "English", "Русский";
    Structures: "ПОСТРОЙКИ", "STRUCTURES";
    Machines: "МАШИНЫ", "MACHINES";
    Credits: "СТЕКЛО", "GLASS";
    Power: "ЭНЕРГИЯ", "POWER";
    LowPower: "НЕХВАТКА ЭНЕРГИИ: стройка вдвое медленнее, радар и турели стоят", "LOW POWER: half build speed, radar and turrets are down";
    Ready: "ГОТОВО", "READY";
    OnHold: "СТОИТ", "ON HOLD";
    Requires: "Нужно", "Requires";
    LineBusy: "Сначала закончите или отмените", "Finish or cancel first";
    QueueFull: "Очередь заполнена", "Queue is full";
    NotEnough: "Не хватает стекла", "Not enough glass";
    Seconds: "с", "s";
    PowerShort: "энергия", "power";
    ClickBuild: "ЛКМ: строить · ПКМ: отменить", "LMB: build · RMB: cancel";
    ClickUnit: "ЛКМ: в очередь (Shift: 5) · ПКМ: убрать", "LMB: queue (Shift: 5) · RMB: remove";
    ClickPlace: "ЛКМ: выбрать место · ПКМ: вернуть стекло", "LMB: choose a site · RMB: refund";
    PadBuild: "A: строить · X: отменить · B: закрыть", "A: build · X: cancel · B: close";
    PlaceAnchor: "Якорь можно вбить на любой скале, которую видят ваши машины. ПКМ или Esc: отложить", "An Anchor can go on any rock your machines can see. RMB or Esc: later";
    PlaceAnchorPad: "Якорь можно вбить на любой скале, которую видят ваши машины. A: поставить · B: отложить", "An Anchor can go on any rock your machines can see. A: place · B: later";
    PlaceHint: "Выберите место на скале. ПКМ или Esc: отложить", "Pick a site on bedrock. RMB or Esc: later";
    PlaceHintPad: "Выберите место на скале. A: поставить · B: отложить", "Pick a site on bedrock. A: place · B: later";
    AttackHint: "Идти с боем: щёлкните цель. ПКМ или Esc: отмена", "Attack-move: click a target. RMB or Esc: cancel";
    Sell: "Продать", "Sell";
    SellAsk: "Точно продать?", "Sell for sure?";
    Yes: "Да", "Yes";
    No: "Нет", "No";
    AttackMove: "Идти с боем [A]", "Attack-move [A]";
    Stop: "Стоп [S]", "Stop [S]";
    AttackMovePad: "Идти с боем [RB]", "Attack-move [RB]";
    StopPad: "Стоп [LB]", "Stop [LB]";
    Health: "Прочность", "Integrity";
    Cargo: "Груз", "Cargo";
    Idle: "Ждёт приказа", "Awaiting orders";
    Moving: "В пути", "On the move";
    Attacking: "Ведёт огонь", "Firing";
    Harvesting: "Собирает стекло", "Lifting glass";
    Unloading: "Разгружается", "Unloading";
    Waiting: "Ждёт очереди на разгрузку", "Waiting to unload";
    Constructing: "Возводится", "Rising";
    Working: "Работает", "Operating";
    Unpowered: "Обесточено", "Unpowered";
    Selected: "Выбрано", "Selected";
    Enemy: "противник", "enemy";
    DockFree: "Разгружает по одному Сборщику", "Unloads one Gleaner at a time";
    DockQueue: "Ждут разгрузки", "Waiting to unload";
    DockBusy: "пора строить ещё одну Печь", "time for another Kiln";
    RallyHint: "ПКМ по земле: точка сбора новых машин", "RMB on ground: rally point for new machines";
    Orders: "ПРИКАЗЫ", "ORDERS";
    MapOffline: "РАДАР ОТКЛЮЧЁН", "RADAR OFFLINE";
    NeedSpire: "Постройте Шпиль", "Build a Spire";
    NeedPower: "Не хватает энергии", "Restore power";
    MapJammed: "Гроза глушит радар", "Storm is jamming the radar";
    StormName: "ГРОЗОВОЙ ФРОНТ", "STORM FRONT";
    StormThreat: "Идёт на вашу базу", "Heading for your base";
    StormAdvice: "Уведите машины с песка на скалу", "Pull machines off the sand onto rock";
    StormBlind: "Внутри бури почти ничего не видно", "Almost nothing can be seen inside it";
    EventUnit: "Машина готова", "Machine ready";
    EventStructure: "Постройка готова: поставьте её", "Structure ready: place it";
    EventAttack: "Нас атакуют!", "We are under attack!";
    EventLowPower: "Не хватает энергии", "Power is short";
    EventStormRising: "Поднимается гроза", "A storm is rising";
    EventStormFading: "Гроза стихает", "The storm is dying down";
    EventLost: "Потеряно", "Lost";
    EventEnemyDown: "Противник повержен", "Enemy defeated";
    SuperWeapon: "Супероружие", "Superweapon";
    Disabled: "Выключено в этом матче", "Switched off in this match";
    OnlyOne: "Можно иметь только один", "Only one may stand";
    Charging: "Ракета готовится", "Preparing the missile";
    ChargeHeld: "Подготовка стоит: не хватает энергии", "On hold: power is short";
    Charged: "Ракета готова", "Missile ready";
    ChargeLeft: "До запуска", "Ready in";
    Kindle: "Запустить ракету", "Launch the missile";
    ClickKindle: "ЛКМ: выбрать цель", "LMB: choose a target";
    KindleHint: "Выберите цель ракеты. ПКМ или Esc: отмена", "Choose the missile's target. RMB or Esc: cancel";
    KindleHintPad: "Выберите цель ракеты. A: запуск · B: отмена", "Choose the missile's target. A: launch · B: cancel";
    KindleOwn: "Заденет ваших!", "Hits your own!";
    SunName: "МАЛОЕ СОЛНЦЕ", "SMALL SUN";
    SunOurs: "Запущено вами", "Launched by you";
    SunTheirs: "Запущено противником. Уводите машины!", "Launched by the enemy. Move your machines!";
    SunLands: "Упадёт через", "Lands in";
    EventSunCharged: "Ракета «Малое солнце» готова", "The Small Sun missile is ready";
    EventSunOurs: "Ракета запущена", "Missile launched";
    EventSunTheirs: "Противник запустил ракету!", "The enemy launched a missile!";
    EventEnemyCrucible: "Противник строит Горн", "The enemy is building a Crucible";
    EventEnemyCharged: "Ракета противника готова", "The enemy missile is ready";
    Online: "ИГРА ПО СЕТИ", "PLAY ONLINE";
    OnlineText: "Один на один с другом, без сервера: ПК и браузер могут играть вместе.", "One on one with a friend, no server: PC and browser can play together.";
    HostTable: "Создать игру", "Host a match";
    HostText: "Вы получите код приглашения. Карта и супероружие берутся из вашего меню.", "You will get an invitation code. The map and superweapon come from your menu.";
    PasteInvitation: "Вставить приглашение", "Paste an invitation";
    JoinText: "Скопируйте код, который прислал друг, и нажмите сюда или Ctrl+V. Если вы оба выбрали одну сторону, вам достанется другая.", "Copy the code your friend sent, then press here or Ctrl+V. If you both chose the same side, you get another one.";
    NetPreparing: "Готовлю код…", "Preparing the code…";
    InvitationStep: "1. Отправьте этот код другу", "1. Send this code to your friend";
    ReplyStep: "2. Скопируйте его ответ и вставьте сюда", "2. Copy the reply and paste it here";
    PasteReply: "Вставить ответ", "Paste the reply";
    ReplyText: "Отправьте этот ответ другу и вернитесь сюда. Он действует 9 минут, бой начнётся сам, когда друг его вставит.", "Send this reply back and return here. It works for 9 minutes, and the match starts by itself once your friend has pasted it.";
    CopyCode: "Скопировать", "Copy";
    Copied: "Скопировано", "Copied";
    CodePrivacy: "В коде есть ваш сетевой адрес: отправляйте его только тому, с кем играете.", "The code contains your network address: send it only to the one you play with.";
    NetConnecting: "Соединяемся…", "Connecting…";
    NetAsleep: "Связь есть! Ждём, пока соперник вернётся в игру…", "Connected! Waiting for the other player to come back to the game…";
    NetWaiting: "Ждём соперника…", "Waiting for the other player…";
    NetMenu: "МЕНЮ", "MENU";
    NetNoPause: "Бой продолжается: по сети паузы нет", "The match goes on: there is no pause online";
    Leave: "Покинуть бой", "Leave the match";
    PartingTitle: "СВЯЗИ НЕТ", "CONNECTION LOST";
    PartingGone: "Соперник вышел, или связь с ним оборвалась.", "The other player left, or the connection broke.";
    PartingNoWay: "Не удалось соединиться напрямую. Попробуйте другую сеть: мобильный интернет и офисные сети часто мешают.", "No direct way was found. Try another network: mobile and office networks often block it.";
    PartingExpired: "Код ответа устарел. Создайте приглашение заново и обменяйтесь кодами быстрее.", "The reply is too old. Make a new invitation and swap the codes sooner.";
    PartingUnable: "Этот браузер не умеет соединяться напрямую.", "This browser cannot make direct connections.";
    PartingVersion: "У вас разные версии игры. Обновите обе.", "You run different versions of the game. Update both.";
    PartingDiverged: "Игры разошлись во мнениях о том, что происходит. Это наша ошибка, начните новый бой.", "The two games disagree about what is going on. This is our fault, please start a new match.";
    AgainAsked: "Ждём соперника…", "Waiting for the other…";
    AgainInvited: "Реванш! Соперник готов", "Rematch! They are ready";
    BadClipboard: "В буфере обмена нет кода, или браузер не дал к нему доступ: разрешите его для этой страницы.", "The clipboard holds no code, or the browser keeps it to itself: allow this page to use it.";
    NextStep: "ЧТО ДЕЛАТЬ", "NEXT STEP";
    Controls: "УПРАВЛЕНИЕ", "CONTROLS";
}

pub fn name(lang: Lang, kind: Kind) -> &'static str {
    use StructureKind::*;
    use UnitKind::*;
    match kind {
        Kind::Unit(Gleaner) => lang.pick("Сборщик", "Gleaner"),
        Kind::Unit(Jackal) => lang.pick("Шакал", "Jackal"),
        Kind::Unit(Mastiff) => lang.pick("Мастиф", "Mastiff"),
        Kind::Unit(Heron) => lang.pick("Цапля", "Heron"),
        Kind::Structure(Anchor) => lang.pick("Якорь", "Anchor"),
        Kind::Structure(Vane) => lang.pick("Ветряк", "Vane"),
        Kind::Structure(Kiln) => lang.pick("Печь", "Kiln"),
        Kind::Structure(Foundry) => lang.pick("Литейня", "Foundry"),
        Kind::Structure(Spire) => lang.pick("Шпиль", "Spire"),
        Kind::Structure(Lance) => lang.pick("Копьё", "Lance"),
        Kind::Structure(Crucible) => lang.pick("Горн", "Crucible"),
    }
}

pub(crate) fn code_error(lang: Lang, error: CodeError) -> &'static str {
    match error {
        CodeError::Empty => lang.pick("Сначала скопируйте код друга.", "Copy your friend's code first."),
        CodeError::Foreign => lang.pick("В буфере обмена не код игры.", "What you copied is not a code of this game."),
        CodeError::Truncated | CodeError::Damaged => lang.pick("Код скопирован не целиком. Скопируйте его ещё раз.", "The code is incomplete. Copy it once more."),
        CodeError::OtherVersion => lang.pick("Код от другой версии игры. Обновите обе.", "The code is from another version of the game. Update both."),
        CodeError::NotAnInvitation => lang.pick("Это код ответа, а нужно приглашение.", "That is a reply, but an invitation is needed."),
        CodeError::NotAReply => lang.pick("Это приглашение, а нужен код ответа.", "That is an invitation, but a reply is needed."),
        CodeError::OwnCode => lang.pick("Это ваш собственный код. Нужен ответ друга.", "That is your own code. You need your friend's reply."),
        CodeError::NotWaiting => lang.pick("Это приглашение больше не ждёт ответа. Создайте новую игру.", "This invitation no longer waits for a reply. Host a new match."),
    }
}

pub fn about(lang: Lang, kind: Kind) -> &'static str {
    use StructureKind::*;
    use UnitKind::*;
    match kind {
        Kind::Unit(Gleaner) => lang.pick("Собирает стекло и везёт в Печь. Без оружия.", "Lifts glass and hauls it to a Kiln. Unarmed."),
        Kind::Unit(Jackal) => lang.pick("Быстрый разведчик. Стаей загоняет Цапель, вышкам и танкам не соперник.", "Fast scout. A pack runs Herons down, but turrets and tanks are too much for it."),
        Kind::Unit(Mastiff) => lang.pick("Основной танк. Крепкий, бьёт постройки и Шакалов, прикрывает Цапель.", "Main tank. Tough, hurts structures and Jackals, shields Herons."),
        Kind::Unit(Heron) => lang.pick("Дальнобойная артиллерия. Бьёт танки и вышки дальше, чем видит: пустите кого-нибудь вперёд. Боится стаи Шакалов.", "Long-range artillery. Hits tanks and turrets from further than it can see, so send someone ahead. Fears packs of Jackals."),
        Kind::Structure(Anchor) => lang.pick(
            "Штаб. Второй можно вбить на любую скалу, которую видят ваши машины: так начинают новую базу. Принимает стекло, но вдвое медленнее Печи.",
            "Headquarters. Another can go on any rock your machines can see, to start a new base. Takes in glass at half the speed of a Kiln.",
        ),
        Kind::Structure(Vane) => lang.pick("Даёт энергию, в грозу вдвое больше. Ловит молнии рядом.", "Supplies power, twice as much in a storm. Catches nearby lightning."),
        Kind::Structure(Kiln) => lang.pick("Быстро принимает стекло, по одному Сборщику. Даёт Сборщика.", "Takes in glass fast, one Gleaner at a time. Comes with a Gleaner."),
        Kind::Structure(Foundry) => lang.pick("Строит машины.", "Builds machines."),
        Kind::Structure(Spire) => lang.pick("Радар: включает карту. Гроза рядом глушит его, запасной Шпиль поодаль выручит.", "Radar: turns on the map. A storm close by jams it; a second Spire further off keeps it on."),
        Kind::Structure(Lance) => lang.pick("Оборонительная турель, крепче двух танков. Без энергии молчит: прячьте Ветряки за ней.", "Defence turret, tougher than two tanks. Silent without power: keep the Vanes behind it."),
        Kind::Structure(Crucible) => lang.pick(
            "Пять минут готовит ракету «Малое солнце», затем бьёт куда укажете. Скала не спасает. Противник узнает.",
            "Prepares a Small Sun missile for five minutes, then strikes where you point. Bedrock is no shelter. The enemy is warned.",
        ),
    }
}

pub fn faction(lang: Lang, f: Faction) -> (&'static str, &'static str) {
    match f {
        Faction::Meridian => (
            lang.pick("Меридиан", "Meridian Survey"),
            lang.pick("Дальше стреляют", "Longer range"),
        ),
        Faction::Cinder => (
            lang.pick("Комбинат Зола", "Cinder Combine"),
            lang.pick("Крепче, но медленнее", "Tougher, but slower"),
        ),
        Faction::Windward => (
            lang.pick("Наветренные", "Windward Compact"),
            lang.pick("Быстрее, но хрупче", "Faster, but frailer"),
        ),
    }
}

pub fn difficulty(lang: Lang, d: Difficulty) -> (&'static str, &'static str) {
    match d {
        Difficulty::Easy => (
            lang.pick("Лёгкая", "Easy"),
            lang.pick("Время освоиться", "Time to learn"),
        ),
        Difficulty::Normal => (
            lang.pick("Обычная", "Normal"),
            lang.pick("Ранние налёты", "Early raids"),
        ),
        Difficulty::Hard => (
            lang.pick("Тяжёлая", "Hard"),
            lang.pick("Удары с разных сторон", "Attacks from several sides"),
        ),
    }
}

pub fn order(lang: Lang, kind: OrderKind) -> &'static str {
    match kind {
        OrderKind::Move => lang.pick("Идти без огня · A: с боем", "Move, hold fire · A: attack-move"),
        OrderKind::Attack => lang.pick("Атаковать", "Attack"),
        OrderKind::AttackMove => lang.pick("Идти с боем", "Attack-move"),
        OrderKind::Harvest => lang.pick("Собирать стекло", "Harvest"),
        OrderKind::Rally => lang.pick("Точка сбора", "Rally point"),
    }
}

pub fn place_error(lang: Lang, e: PlaceError) -> &'static str {
    match e {
        PlaceError::OutOfBounds => lang.pick("За краем карты", "Off the map"),
        PlaceError::NeedsRock => lang.pick("Нужна скала", "Needs bedrock"),
        PlaceError::Occupied => lang.pick("Место занято", "Site is occupied"),
        PlaceError::TooFarFromBase => lang.pick("Слишком далеко от базы", "Too far from your base"),
        PlaceError::NotScouted => lang.pick("Подведите сюда машину", "Bring a machine here first"),
        PlaceError::NothingReady => lang.pick("Постройка не готова", "Nothing ready to place"),
    }
}

/// Compass-like name of a screen direction (+y down).
pub fn bearing(lang: Lang, d: Vec2) -> &'static str {
    let names = [
        ("справа", "east"),
        ("снизу справа", "south-east"),
        ("снизу", "south"),
        ("снизу слева", "south-west"),
        ("слева", "west"),
        ("сверху слева", "north-west"),
        ("сверху", "north"),
        ("сверху справа", "north-east"),
    ];
    let octant = (d.y.atan2(d.x) / std::f32::consts::FRAC_PI_4).round() as i32;
    let (ru, en) = names[octant.rem_euclid(8) as usize];
    lang.pick(ru, en)
}

/// Full control list for the pause screen.
pub fn controls(lang: Lang, pad: bool) -> &'static [(&'static str, &'static str)] {
    match (lang, pad) {
        (Lang::Ru, false) => &[
            ("ЛКМ / рамка", "выбрать (Shift: добавить)"),
            ("Двойной щелчок", "все такого типа на экране"),
            ("ПКМ", "идти, атаковать, собирать, точка сбора"),
            ("A, затем ЛКМ", "идти с боем"),
            ("S", "стоп"),
            ("Tab", "вся армия"),
            ("Ctrl/Alt+1…9, 1…9", "назначить / вызвать отряд"),
            ("Z X C V B N M", "постройки (Shift: отменить)"),
            ("R T F G", "машины (Shift: убрать)"),
            ("WASD, стрелки, край", "камера (A и S при выбранных машинах — приказы)"),
            ("F11", "во весь экран"),
            ("Колесо / Q E", "масштаб / поворот"),
            ("Средняя кнопка", "тащить карту (Alt: вращать)"),
            ("H / Пробел", "база / последнее событие"),
            ("Del", "продать постройку"),
            ("Esc / P, L", "пауза, язык"),
        ],
        (Lang::En, false) => &[
            ("LMB / drag", "select (Shift: add)"),
            ("Double click", "all of that type on screen"),
            ("RMB", "move, attack, harvest, rally"),
            ("A, then LMB", "attack-move"),
            ("S", "stop"),
            ("Tab", "whole army"),
            ("Ctrl/Alt+1…9, 1…9", "set / recall group"),
            ("Z X C V B N M", "structures (Shift: cancel)"),
            ("R T F G", "machines (Shift: remove)"),
            ("WASD, arrows, edge", "camera (A and S give orders when machines are selected)"),
            ("F11", "fullscreen"),
            ("Wheel / Q E", "zoom / rotate"),
            ("Middle drag", "pan (Alt: rotate)"),
            ("H / Space", "base / latest event"),
            ("Del", "sell structure"),
            ("Esc / P, L", "pause, language"),
        ],
        (Lang::Ru, true) => &[
            ("Левый стик / правый", "курсор / камера"),
            ("A (держать)", "выбрать, рамка"),
            ("X", "идти, атаковать, собирать"),
            ("RB / LB", "идти с боем / стоп"),
            ("Y", "круговое меню стройки"),
            ("B", "отмена"),
            ("LT / RT", "масштаб"),
            ("Крестовина ↑ ↓", "вся армия / событие"),
            ("Крестовина ← →", "поворот"),
            ("Start", "пауза"),
        ],
        (Lang::En, true) => &[
            ("Left / right stick", "cursor / camera"),
            ("A (hold)", "select, box"),
            ("X", "move, attack, harvest"),
            ("RB / LB", "attack-move / stop"),
            ("Y", "radial build menu"),
            ("B", "cancel"),
            ("LT / RT", "zoom"),
            ("D-pad up / down", "whole army / latest event"),
            ("D-pad left / right", "rotate"),
            ("Start", "pause"),
        ],
    }
}
