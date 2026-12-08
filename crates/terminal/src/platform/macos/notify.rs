//! Notifications through the User Notifications framework, as the app they come from: a click
//! on one brings its window forward. Not bundled (`cargo run`), the framework has no app to
//! post as and throws: osascript posts them then.

use std::cell::Cell;

use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, ProtocolObject},
};
use objc2_foundation::{NSBundle, NSDictionary, NSError, NSNumber, NSObjectProtocol, NSString, NSUUID};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use subline_terminal_core::window::spawn_detached;

use super::app;

const WINDOW: &str = "window";

thread_local! {
    /// Asked for the permission to post, this run.
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the program runs as the app, with a bundle to post as.
fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

/// Takes the notifications' clicks, once the app is up.
pub fn listen(mtm: MainThreadMarker) {
    if !bundled() {
        return;
    }
    let delegate = Delegate::new(mtm);
    UNUserNotificationCenter::currentNotificationCenter().setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center holds its delegate weakly: this one lives as long as the app.
    std::mem::forget(delegate);
}

/// A notification from window `window`.
pub fn post(title: &str, body: &str, window: u64) {
    if !bundled() {
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let script = format!("display notification {} with title {}", quote(body), quote(title));
        drop(spawn_detached(std::process::Command::new("osascript").args(["-e", &script])));
        return;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    if !ASKED.replace(true) {
        let told = RcBlock::new(|granted: Bool, error: *mut NSError| {
            if !granted.as_bool() {
                // Safety: the error is the framework's, valid for this call or null.
                let why = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_default();
                eprintln!("subline-terminal: notifications not allowed {why}");
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound, &told);
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    let key = NSString::from_str(WINDOW);
    let id = NSNumber::new_u64(window);
    let info = NSDictionary::<NSString, AnyObject>::from_slices(&[&*key], &[&*id as &AnyObject]);
    // Safety: a dictionary of a string to a number, property-list values as userInfo wants; its
    // keys are objects as any dictionary's are.
    unsafe { content.setUserInfo(&Retained::cast_unchecked::<NSDictionary>(info)) };
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSUUID::UUID().UUIDString(), &content, None);
    let added = RcBlock::new(|error: *mut NSError| {
        // Safety: as above.
        if let Some(e) = unsafe { error.as_ref() } {
            eprintln!("subline-terminal: a notification not posted: {}", e.localizedDescription());
        }
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&added));
}

define_class!(
    // Safety: NSObject has no subclassing requirements; Delegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SublineTerminalNotificationDelegate"]
    struct Delegate;

    // Safety: NSObject, the superclass, implements the protocol.
    unsafe impl NSObjectProtocol for Delegate {}

    // Safety: each method has the selector, the arguments and the return type the protocol declares.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Shown while the app is in front too: the window that posted is not the one looked at.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(&self, _: &UNUserNotificationCenter, _: &UNNotification, done: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>) {
            done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List | UNNotificationPresentationOptions::Sound,));
        }

        /// Clicked: its window comes forward.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(&self, _: &UNUserNotificationCenter, response: &UNNotificationResponse, done: &block2::DynBlock<dyn Fn()>) {
            let info = response.notification().request().content().userInfo();
            let window = info.objectForKey(&NSString::from_str(WINDOW)).and_then(|n| n.downcast::<NSNumber>().ok()).map(|n| n.as_u64());
            if let Some(window) = window {
                app(move |app| app.bring(window));
            }
            done.call(());
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // Safety: NSObject's init.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}
