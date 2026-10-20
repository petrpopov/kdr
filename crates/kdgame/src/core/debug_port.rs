//! Отладочный порт (`-debugport N`): подключение к живой игре снаружи, как `jcmd` у JVM.
//!
//! НЕ флаг оригинала — диагностика порта. Без флага нет ни потока, ни сокета. Слушает только
//! `127.0.0.1`. Протокол построчный: клиент шлёт одну команду строкой, игра отвечает текстом,
//! конец ответа — строка из одной точки `.`.
//!
//! Поток сокета ничего не исполняет: строка уходит каналом в главный поток, где её разбирает
//! [`serve`] между кадрами (сцена уровня зовёт его в начале своего тика — состояние целое, не на
//! середине кадра). Ответ возвращается обратно каналом. Нет уровня или кадры не идут — клиент
//! через [`REPLY_TIMEOUT`] получает честное «нет ответа».
//!
//! Пауза логики ([`logic_gate`]) живёт здесь же, процессным состоянием: сцена спрашивает перед
//! кадром логики, рисование идёт всегда.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Сколько клиент ждёт ответа главного потока.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(3);

/// Строка-граница конца ответа.
pub const END_OF_REPLY: &str = ".";

/// Запрос из потока сокета в главный: строка команды и куда вернуть ответ.
#[derive(Debug)]
pub struct Request {
    pub line: String,
    pub reply: Sender<String>,
}

static INBOX: OnceLock<Mutex<Receiver<Request>>> = OnceLock::new();
static PAUSE: Mutex<Pause> = Mutex::new(Pause {
    paused: false,
    steps: 0,
});

/// Пауза логики уровня: стоит ли и сколько кадров ещё пропустить сквозь паузу.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pause {
    paused: bool,
    steps: u32,
}

/// Разобранная команда.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    State,
    Ring,
    Ai,
    Body(usize),
    Inv(usize),
    Bodies,
    Squad,
    Walks,
    Icons,
    Cursor,
    Campaign,
    Pause,
    Resume,
    Step(u32),
    Dump,
}

/// Текст `help`.
pub const HELP: &str = "\
help            этот список
state           снимок причины (то же, что строка STALL)
ring            чей ход, номер хода, места кольца, прогресс
ai              стороны ИИ: дети по порядку, курсор, spent, состояние узла, счётчики страховки
body <N>        одно тело: имя, сторона, гекс, позиция, очки хода, поза, активность, видимые враги
inv <N>         снаряжение тела: голова, броня, руки, колени, импланты, рюкзак, быстрый доступ; здоровье, опыт, прокачка
bodies          короткая таблица всех тел (с рисуемым экземпляром и его видом)
squad           отряд по порядку списка и панели: номер тела, имя, есть ли фигура
walks           активные ходьбы, поворот, выстрел, гранаты, очередь реакции
icons           значки врагов по порядку: номер, тело, ячейка, виден ли отрядом сейчас
cursor          что под курсором мыши прямо сейчас: гекс, цель (тело/труп/объект/гекс), менеджер и вид курсора, причина выбора, предметы на земле рядом
campaign        очередь скриптовых актов
pause           остановить логику уровня (кадр рисуется)
resume          снять паузу
step [n]        прогнать n кадров логики (по умолчанию 1) и снова встать
dump            снимок сцены, как F11";

/// Разбор строки команды; ошибка — текст для клиента.
pub fn parse(line: &str) -> Result<Command, String> {
    let mut words = line.split_whitespace();
    let Some(head) = words.next() else {
        return Err("пустая команда; help — список".to_owned());
    };
    let arg = words.next();
    let number = |what: &str| -> Result<usize, String> {
        arg.ok_or_else(|| format!("{head}: нужен {what}"))?
            .parse()
            .map_err(|_| format!("{head}: {what} должен быть числом"))
    };
    let command = match head {
        "help" | "?" => Command::Help,
        "state" => Command::State,
        "ring" => Command::Ring,
        "ai" => Command::Ai,
        "body" => Command::Body(number("номер тела")?),
        "inv" => Command::Inv(number("номер тела")?),
        "bodies" => Command::Bodies,
        "squad" => Command::Squad,
        "walks" => Command::Walks,
        "icons" => Command::Icons,
        "cursor" => Command::Cursor,
        "campaign" => Command::Campaign,
        "pause" => Command::Pause,
        "resume" => Command::Resume,
        "step" => Command::Step(match arg {
            None => 1,
            Some(_) => u32::try_from(number("число кадров")?)
                .map_err(|_| "step: слишком много кадров".to_owned())?,
        }),
        "dump" => Command::Dump,
        other => return Err(format!("неизвестная команда {other:?}; help — список")),
    };
    Ok(command)
}

/// Порт из настроек (YOLO `port.yolo.debug_port`, `0` — нет): для запуска без флага `-debugport`. Засевает реестр с диска, поэтому звать после `config::set_game_root`.
#[must_use]
pub fn port_from_config() -> Option<u16> {
    let _ = crate::core::config::registry();
    if !crate::core::yolo::enabled() {
        return None;
    }
    let port = crate::core::config::registry_int(crate::core::config::YOLO_DEBUG_PORT_KEY);
    u16::try_from(port).ok().filter(|&port| port != 0)
}

/// Поднять порт: сокет на `127.0.0.1:port` и поток приёма. Повторный вызов — ошибка.
pub fn start(port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let (sender, receiver) = mpsc::channel();
    INBOX.set(Mutex::new(receiver)).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "debug port already started",
        )
    })?;
    std::thread::Builder::new()
        .name("kdr-debugport".to_owned())
        .spawn(move || accept_loop(&listener, &sender))?;
    Ok(())
}

/// Клиенты по одному: следующий принимается, когда предыдущий отключился.
fn accept_loop(listener: &TcpListener, sender: &Sender<Request>) {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                if let Err(error) = serve_client(stream, sender) {
                    eprintln!("kdrport debugport: клиент отвалился: {error}");
                }
            }
            Err(error) => eprintln!("kdrport debugport: accept: {error}"),
        }
    }
}

fn serve_client(stream: TcpStream, sender: &Sender<Request>) -> std::io::Result<()> {
    let mut writer = stream.try_clone()?;
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = ask_main_thread(sender, line);
        write_reply(&mut writer, &answer)?;
    }
    Ok(())
}

/// Отдать строку главному потоку и дождаться ответа.
pub fn ask_main_thread(sender: &Sender<Request>, line: String) -> String {
    let (reply, answer) = mpsc::channel();
    if sender.send(Request { line, reply }).is_err() {
        return "главный поток не принимает команды".to_owned();
    }
    answer.recv_timeout(REPLY_TIMEOUT).unwrap_or_else(|_| {
        "нет ответа: игра не на уровне или кадры уровня не идут (меню, ролик, загрузка)".to_owned()
    })
}

/// Ответ с границей: текст, затем строка `.`.
pub fn write_reply(writer: &mut impl Write, answer: &str) -> std::io::Result<()> {
    let body = answer.trim_end_matches('\n');
    if !body.is_empty() {
        writeln!(writer, "{body}")?;
    }
    writeln!(writer, "{END_OF_REPLY}")?;
    writer.flush()
}

/// Главный поток: ответить на всё, что пришло. Без порта — ничего. Не блокирует.
pub fn serve(handler: impl FnMut(&str) -> String) {
    let Some(inbox) = INBOX.get() else {
        return;
    };
    let Ok(inbox) = inbox.lock() else {
        return;
    };
    drain(&inbox, handler);
}

/// Ответить на все ждущие запросы очереди `inbox` (вынесено ради теста без сокета).
pub fn drain(inbox: &Receiver<Request>, mut handler: impl FnMut(&str) -> String) {
    while let Ok(request) = inbox.try_recv() {
        let answer = handler(&request.line);
        // Клиент мог уйти по таймауту — ответ некому отдать, это не ошибка.
        let _ = request.reply.send(answer);
    }
}

/// Поставить или снять паузу логики.
pub fn set_paused(paused: bool) {
    if let Ok(mut pause) = PAUSE.lock() {
        *pause = Pause { paused, steps: 0 };
    }
}

/// Пропустить сквозь паузу ещё `n` кадров логики (пауза ставится, если её не было).
pub fn step(n: u32) {
    if let Ok(mut pause) = PAUSE.lock() {
        pause.paused = true;
        pause.steps = pause.steps.saturating_add(n);
    }
}

/// Стоит ли логика на паузе (без учёта шагов).
#[must_use]
pub fn is_paused() -> bool {
    PAUSE.lock().is_ok_and(|pause| pause.paused)
}

/// Спрашивается раз за кадр перед логикой уровня: `true` — гонять кадр логики. Шаг расходуется здесь.
#[must_use]
pub fn logic_gate() -> bool {
    let Ok(mut pause) = PAUSE.lock() else {
        return true;
    };
    if !pause.paused {
        return true;
    }
    if pause.steps > 0 {
        pause.steps -= 1;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_parse() {
        assert_eq!(parse("ai"), Ok(Command::Ai));
        assert_eq!(parse("  body 29 "), Ok(Command::Body(29)));
        assert_eq!(parse("inv 6"), Ok(Command::Inv(6)));
        assert_eq!(parse("squad"), Ok(Command::Squad));
        assert!(parse("inv").is_err());
        assert_eq!(parse("step"), Ok(Command::Step(1)));
        assert_eq!(parse("step 10"), Ok(Command::Step(10)));
        assert!(parse("body").is_err());
        assert!(parse("body x").is_err());
        assert!(parse("").is_err());
        assert!(parse("frobnicate").is_err());
    }

    #[test]
    fn reply_ends_with_a_dot_line() {
        let mut out = Vec::new();
        write_reply(&mut out, "a\nb\n").expect("write to a Vec");
        assert_eq!(String::from_utf8(out).expect("utf8"), "a\nb\n.\n");
        let mut out = Vec::new();
        write_reply(&mut out, "").expect("write to a Vec");
        assert_eq!(String::from_utf8(out).expect("utf8"), ".\n");
    }

    /// Полный круг по настоящему TCP: клиент шлёт строку, главный поток отвечает, клиент читает до строки `.`.
    #[test]
    fn a_round_trip_over_a_real_socket_ends_with_the_dot_line() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind a free port");
        let address = listener.local_addr().expect("local addr");
        let (sender, inbox) = mpsc::channel();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            serve_client(stream, &sender).expect("serve");
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client.write_all(b"ai\n").expect("send");
        let mut reader = BufReader::new(client.try_clone().expect("clone"));
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut answered = false;
        while !answered && std::time::Instant::now() < deadline {
            drain(&inbox, |line| {
                answered = true;
                format!("line one\nasked {line}")
            });
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut got = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("read");
            let line = line.trim_end().to_owned();
            if line == END_OF_REPLY {
                break;
            }
            got.push(line);
        }
        assert_eq!(got, ["line one", "asked ai"]);
    }

    /// Единственный тест, трогающий процессную паузу.
    #[test]
    fn pause_lets_through_exactly_the_stepped_frames() {
        assert!(logic_gate(), "без паузы логика идёт");
        set_paused(true);
        assert!(!logic_gate());
        step(2);
        assert!(logic_gate());
        assert!(logic_gate());
        assert!(!logic_gate());
        assert!(is_paused());
        set_paused(false);
        assert!(logic_gate());
    }

    /// Команда, отправленная из другого потока, исполняется там, где зовут `drain`, и ответ доходит до отправителя.
    #[test]
    fn a_command_runs_on_the_draining_thread() {
        let (sender, inbox) = mpsc::channel();
        let main_thread = std::thread::current().id();
        let client = std::thread::spawn(move || ask_main_thread(&sender, "ring".to_owned()));
        let mut ran_on = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while ran_on.is_none() && std::time::Instant::now() < deadline {
            drain(&inbox, |line| {
                ran_on = Some(std::thread::current().id());
                format!("got {line}")
            });
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ran_on, Some(main_thread));
        assert_eq!(client.join().expect("client thread"), "got ring");
    }
}
