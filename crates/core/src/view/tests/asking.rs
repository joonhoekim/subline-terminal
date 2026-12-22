//! What ssh asks as a machine is reached: shown and answered in the window, one at a time.

use subline_terminal_proto::remote::ask::Talk;

use super::*;

const UNKNOWN: &str = "The authenticity of host 'box (10.0.0.2)' can't be established.\nED25519 key fingerprint is SHA256:abc+/.\nThis key is not known by any other names.\nAre you sure you want to continue connecting (yes/no/[fingerprint])? ";

/// What the window hears of the machine being reached, on the way to it.
struct Reaching {
    id: ConnId,
    hears: std::sync::mpsc::Receiver<Option<Notice>>,
}

/// `box` chosen in the remote dialog, its ssh asking `asks`.
fn reach(asks: &[(&'static str, &'static str)]) -> (Rig, Reaching) {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let reaching = reach_with(&mut rig, asks);
    (rig, reaching)
}

fn reach_with(rig: &mut Rig, asks: &[(&'static str, &'static str)]) -> Reaching {
    rig.far.borrow_mut().asks = asks.to_vec();
    rig.view.open_remote();
    rig.view.palette.as_mut().unwrap().typed("box");
    rig.view.effects();
    press_key(rig, Keysym::Return);
    let (id, stream) = rig.view.effects().into_iter().find_map(|e| if let Effect::Listen(id, s) = e { Some((id, s)) } else { None }).unwrap();
    let (sender, hears) = std::sync::mpsc::channel();
    crate::window::listen(id, stream, move |_, event| drop(sender.send(event)));
    Reaching { id, hears }
}

impl Reaching {
    /// Heard until `done`.
    fn until(&self, rig: &mut Rig, done: impl Fn(&Rig) -> bool) {
        while !done(rig) {
            let notice = self.hears.recv_timeout(Duration::from_secs(10)).expect("more to hear");
            rig.view.heard(self.id, notice);
        }
    }
}

fn type_keys(rig: &mut Rig, text: &str) {
    for c in text.chars() {
        rig.key(&key(c));
    }
}

fn said(rig: &Rig) -> String {
    rig.view.asked_rows().iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// A question is shown: not only the keys held after an answer.
fn asks(rig: &Rig) -> bool {
    !rig.view.asked_rows().is_empty()
}

fn line(rig: &Rig) -> String {
    rig.view.probe_state().context.unwrap().0
}

fn answers(rig: &Rig) -> Vec<String> {
    rig.far.borrow().answered.lock().unwrap().clone()
}

#[test]
fn a_password_is_asked_and_its_letters_are_shown_nowhere() {
    let (mut rig, reaching) = reach(&[("", "me@box's password: ")]);
    reaching.until(&mut rig, |rig| rig.view.asked());
    assert!(said(&rig).contains("box") && said(&rig).contains("me@box's password:"), "{}", said(&rig));
    type_keys(&mut rig, "geheimX");
    press_key(&mut rig, Keysym::BackSpace);
    rig.view.paste("-1\n".into());
    let line = rig.view.probe_state().context.unwrap().0;
    assert_eq!(line, "box › ••••••••▏");
    assert!(rig.inputs().is_empty(), "nothing goes to the session");
    press_key(&mut rig, Keysym::Return);
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    assert_eq!(answers(&rig), ["geheim-1"]);
    assert!(!rig.view.asked());
    assert!(rig.view.effects().iter().any(|e| matches!(e, Effect::OpenMachine(Some(host)) if host == "box")));
}

#[test]
fn a_key_never_seen_is_accepted_by_yes_or_its_fingerprint_and_by_no_enter_alone() {
    for answer in ["yes", "SHA256:abc+/"] {
        let (mut rig, reaching) = reach(&[("", UNKNOWN)]);
        reaching.until(&mut rig, |rig| rig.view.asked());
        assert!(said(&rig).contains("SHA256:abc+/"), "{}", said(&rig));
        press_key(&mut rig, Keysym::Return);
        type_keys(&mut rig, "SHA256:other");
        press_key(&mut rig, Keysym::Return);
        assert!(rig.view.asked() && answers(&rig).is_empty());
        type_keys(&mut rig, answer);
        assert!(rig.view.probe_state().context.unwrap().0.contains(answer), "not a secret");
        press_key(&mut rig, Keysym::Return);
        reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
        assert_eq!(answers(&rig), [answer]);
    }
}

#[test]
fn a_password_not_taken_is_asked_again_and_said_so_and_a_code_after_it_is_another_question() {
    let (mut rig, reaching) = reach(&[("", "Password: "), ("", "Password: "), ("", "Verification code: ")]);
    let again = (lang::t().ask_again)("box");
    for (i, (words, repeated)) in [("Password:", false), ("Password:", true), ("Verification code:", false)].into_iter().enumerate() {
        reaching.until(&mut rig, asks);
        assert!(said(&rig).contains(words), "{}", said(&rig));
        assert_eq!(said(&rig).contains(&again), repeated);
        type_keys(&mut rig, &i.to_string());
        press_key(&mut rig, Keysym::Return);
    }
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    assert_eq!(answers(&rig), ["0", "1", "2"]);
}

#[test]
fn esc_gives_the_machine_up_and_the_keys_go_back() {
    let (mut rig, reaching) = reach(&[("", "Password: ")]);
    reaching.until(&mut rig, |rig| rig.view.asked());
    type_keys(&mut rig, "ge");
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.asked() && rig.view.reaching.is_none());
    assert_eq!(rig.view.palette.as_ref().unwrap().reach, None, "the dialog is as before");
    // Its end, heard late, opens nothing.
    while let Ok(Some(notice)) = reaching.hears.recv_timeout(Duration::from_secs(10)) {
        rig.view.heard(reaching.id, Some(notice));
    }
    rig.view.heard(reaching.id, None);
    assert!(!rig.view.effects().iter().any(|e| matches!(e, Effect::OpenMachine(_))));
    assert!(answers(&rig).is_empty());
}

#[test]
fn a_press_elsewhere_leaves_the_question_and_a_small_window_shows_the_question_itself() {
    let (mut rig, reaching) = reach(&[("", UNKNOWN)]);
    reaching.until(&mut rig, |rig| rig.view.asked());
    left_press(&mut rig, (60.0, 60.0));
    left_release(&mut rig, (60.0, 60.0));
    assert!(rig.view.asked() && rig.view.palette.is_some());
    rig.view.set_size((240, 120));
    let rows = rig.view.asked_rows();
    assert!(rows.last().unwrap().text.contains("?"), "{:?}", said(&rig));
    assert!(rows.iter().all(|l| l.rect.y >= 0.0), "within the window");
}

#[test]
fn the_rest_of_an_answer_ssh_waits_for_no_more_goes_nowhere() {
    let mut rig = Rig::new(Start::New(None));
    rig.attached(&["$ "], Modes::default());
    let (ends, ended) = std::sync::mpsc::channel();
    rig.far.borrow_mut().ends = Some(ended);
    let reaching = reach_with(&mut rig, &[("", "Password: ")]);
    reaching.until(&mut rig, |rig| rig.view.asked());
    rig.view.palette = None;
    type_keys(&mut rig, "geh");
    ends.send(()).unwrap();
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    type_keys(&mut rig, "eim");
    rig.view.paste("geheim".into());
    let line = rig.view.probe_state().context.unwrap().0;
    assert_eq!(line, (lang::t().ask_over)("box"));
    press_key(&mut rig, Keysym::Return);
    assert!(!rig.view.asked() && rig.inputs().is_empty(), "neither the letters nor the Enter");
    type_keys(&mut rig, "l");
    assert_eq!(rig.inputs().len(), 1, "and then the keys are the session's");
}

#[test]
fn a_long_text_of_the_machine_does_not_hide_whose_it_is() {
    let words: &'static str = Box::leak(format!("(me@box) \n{}Enter passphrase for key '/home/me/.ssh/id': ", "x\n".repeat(50)).into_boxed_str());
    let (mut rig, reaching) = reach(&[("", words)]);
    reaching.until(&mut rig, |rig| rig.view.asked());
    let said = said(&rig);
    assert!(said.contains(&(lang::t().ask_title)("box")) && said.contains("(me@box)") && said.contains("passphrase"), "{said}");
}

#[test]
fn what_is_typed_after_an_answer_waits_for_the_next_question_and_never_reaches_the_session() {
    let (mut rig, reaching) = reach(&[("", "Password: "), ("", "Password: ")]);
    reaching.until(&mut rig, asks);
    type_keys(&mut rig, "wrong");
    press_key(&mut rig, Keysym::Return);
    // ssh is at work now: nothing is asked.
    assert!(!asks(&rig) && rig.view.asked());
    type_keys(&mut rig, "geX");
    press_key(&mut rig, Keysym::BackSpace);
    press_key(&mut rig, Keysym::Return);
    rig.view.paste("he".into());
    assert_eq!(line(&rig), format!("{} › ••••▏", (lang::t().reaching)("box")));
    reaching.until(&mut rig, asks);
    assert_eq!(line(&rig), "box › ••••▏", "it is the start of the next answer");
    type_keys(&mut rig, "im");
    press_key(&mut rig, Keysym::Return);
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    assert_eq!(answers(&rig), ["wrong", "geheim"]);
    assert!(!rig.view.asked() && rig.inputs().is_empty());
}

#[test]
fn what_is_typed_after_an_answer_is_not_shown_by_a_question_whose_answer_shows() {
    let (mut rig, reaching) = reach(&[("", "Password: "), ("", UNKNOWN)]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    type_keys(&mut rig, "geheim");
    reaching.until(&mut rig, asks);
    assert_eq!(line(&rig), "box › ▏");
}

#[test]
fn what_is_typed_while_ssh_gets_through_is_dropped_and_said_so() {
    let (mut rig, reaching) = reach(&[("", "Password: ")]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    type_keys(&mut rig, "geh");
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    type_keys(&mut rig, "eim");
    rig.view.input_method("비".into(), None);
    assert_eq!(rig.view.ime.preedit, "", "it would show in the pane");
    assert_eq!(line(&rig), (lang::t().ask_over)("box"));
    press_key(&mut rig, Keysym::Return);
    assert!(!rig.view.asked() && rig.inputs().is_empty());
    type_keys(&mut rig, "l");
    assert_eq!(rig.inputs().len(), 1, "and then the keys are the session's");
}

#[test]
fn esc_gives_the_machine_up_while_ssh_is_at_work_on_an_answer() {
    let (mut rig, reaching) = reach(&[("", "Password: "), ("", "Password: ")]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    type_keys(&mut rig, "ge");
    press_key(&mut rig, Keysym::Escape);
    assert!(!rig.view.asked() && rig.view.reaching.is_none() && rig.inputs().is_empty());
}

#[test]
fn what_is_being_composed_as_ssh_gets_through_reaches_no_session() {
    let (mut rig, reaching) = reach(&[("", "Password: ")]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    rig.view.input_method("비".into(), None);
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    assert_eq!(rig.view.ime.preedit, "", "it would show in the pane");
    rig.view.input_method(String::new(), Some("비".into()));
    assert!(rig.inputs().is_empty());
    assert_eq!(line(&rig), (lang::t().ask_over)("box"));
}

#[test]
fn the_rest_of_a_password_is_not_shown_by_a_question_whose_answer_shows() {
    let (mut rig, reaching) = reach(&[("", "Password: "), ("", UNKNOWN)]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    type_keys(&mut rig, "geh");
    reaching.until(&mut rig, asks);
    type_keys(&mut rig, "yes");
    assert_eq!(line(&rig), "box › •••▏");
    // Once it is gone, what is typed is an answer again.
    rig.hold(Modifiers { ctrl: true, ..Modifiers::default() });
    rig.key(&key('u'));
    rig.hold(Modifiers::default());
    type_keys(&mut rig, "yes");
    assert_eq!(line(&rig), "box › yes▏");
}

#[test]
fn a_paste_asked_for_as_a_secret_and_read_later_goes_nowhere_else() {
    let (mut rig, reaching) = reach(&[("", "Password: ")]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    rig.view.paste_clipboard();
    reaching.until(&mut rig, |rig| rig.view.reaching.is_none());
    rig.view.paste("geheim".into());
    assert!(rig.inputs().is_empty() && !rig.view.asked());
    rig.view.paste_clipboard();
    rig.view.paste("ls".into());
    assert_eq!(rig.inputs().len(), 1, "and the next one is the session's");

    let (mut rig, reaching) = reach(&[("", "Password: "), ("", UNKNOWN)]);
    reaching.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    rig.view.paste_clipboard();
    reaching.until(&mut rig, asks);
    rig.view.paste("geheim".into());
    assert_eq!(line(&rig), "box › ▏");
}

/// A window on `lab` is tried again, and asks about its key while the user types what comes after
/// the password of `box`.
#[test]
fn what_is_typed_after_an_answer_is_no_answer_to_another_machine() {
    let (mut rig, box_asks) = reach(&[("", "Password: "), ("", "Password: ")]);
    box_asks.until(&mut rig, asks);
    press_key(&mut rig, Keysym::Return);
    type_keys(&mut rig, "geh");
    let talk = Talk::new(|| {});
    let (program, window) = proto::Stream::pair().unwrap();
    let lab = std::thread::spawn(move || proto::remote::ask::ask(program, "", UNKNOWN));
    talk.hear(window).unwrap();
    rig.view.questions_of(ConnId::numbered(9999), "lab", &talk);
    assert!(!asks(&rig) && line(&rig) == format!("{} › •••▏", (lang::t().reaching)("box")), "{}", line(&rig));
    type_keys(&mut rig, "eim");
    box_asks.until(&mut rig, asks);
    assert_eq!(line(&rig), "box › ••••••▏", "box first");
    press_key(&mut rig, Keysym::Return);
    assert!(said(&rig).contains("SHA256") && line(&rig) == "lab › ▏", "{}", line(&rig));
    box_asks.until(&mut rig, |rig| rig.view.reaching.is_none());
    assert_eq!(answers(&rig), ["", "geheim"]);
    type_keys(&mut rig, "yes");
    press_key(&mut rig, Keysym::Return);
    assert_eq!(lab.join().unwrap().unwrap(), b"yes");
}
