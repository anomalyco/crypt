//! A person's picture from the Mac's Contacts, shown beside their messages in the reader. The app
//! asks for access once, from Settings (never at launch); without it nothing is read and nothing
//! prompts. Every call is a no-op off macOS; each may be made from any thread.

/// Whether the app may read Contacts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactsAccess {
    /// The person hasn't been asked yet.
    NotAsked,
    Denied,
    /// Not the person's to give (a profile or parental controls forbid it).
    Restricted,
    Allowed,
    /// Only the contacts the person picked (macOS 15 and later).
    Limited,
}

/// Whether the app may read Contacts, as the system says now. Never prompts. Any thread.
pub fn contacts_access() -> ContactsAccess {
    #[cfg(target_os = "macos")]
    return mac::access();
    #[cfg(not(target_os = "macos"))]
    ContactsAccess::Denied
}

/// Asks the person to let the app read Contacts (the system shows its question once; later calls
/// only read the answer). `done` gets whether access was given, once, on a thread of the
/// system's. Off macOS it gets false straight away. The bundle must carry
/// NSContactsUsageDescription, or the system ends the process.
pub fn ask_contacts_access(done: impl FnOnce(bool) + Send + 'static) {
    #[cfg(target_os = "macos")]
    mac::ask(done);
    #[cfg(not(target_os = "macos"))]
    done(false);
}

/// The picture Contacts has for the person with this email address (matched without regard to
/// case), as the PNG or JPEG bytes the framework stores; None without one, without access
/// (Allowed or Limited; this never prompts) or on any error. It reads the Contacts database and
/// may wait on it, so call it off the main thread (any other thread may).
pub fn contact_picture(address: &str) -> Option<Vec<u8>> {
    let address = address.trim();
    if address.is_empty() || !matches!(contacts_access(), ContactsAccess::Allowed | ContactsAccess::Limited) {
        return None;
    }
    #[cfg(target_os = "macos")]
    return mac::picture(address);
    #[cfg(not(target_os = "macos"))]
    None
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use std::ffi::{CString, c_void};
    use std::sync::Mutex;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send, msg_send_id};

    use super::ContactsAccess;

    type Id = *mut AnyObject;

    /// CNEntityTypeContacts.
    const CONTACTS: isize = 0;

    #[link(name = "Contacts", kind = "framework")]
    unsafe extern "C" {
        static CNContactThumbnailImageDataKey: *const AnyObject;
        static CNContactImageDataAvailableKey: *const AnyObject;
    }

    /// An autoreleased NSString, or nil for a string with a NUL in it.
    fn ns(s: &str) -> Id {
        let Ok(c) = CString::new(s) else { return std::ptr::null_mut() };
        // SAFETY: a valid NUL-terminated UTF-8 C string, copied by NSString.
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    /// A new contact store, or None when out of memory.
    fn store() -> Option<Retained<AnyObject>> {
        // SAFETY: CNContactStore's +new (+1, released when the Retained drops); any thread.
        unsafe { msg_send_id![class!(CNContactStore), new] }
    }

    pub(super) fn access() -> ContactsAccess {
        // SAFETY: a class method any thread may call; CNAuthorizationStatus is an NSInteger:
        // 0 not determined, 1 restricted, 2 denied, 3 authorized, 4 limited (macOS 15).
        let status: isize = unsafe { msg_send![class!(CNContactStore), authorizationStatusForEntityType: CONTACTS] };
        match status {
            0 => ContactsAccess::NotAsked,
            1 => ContactsAccess::Restricted,
            3 => ContactsAccess::Allowed,
            4 => ContactsAccess::Limited,
            _ => ContactsAccess::Denied,
        }
    }

    pub(super) fn ask(done: impl FnOnce(bool) + Send + 'static) {
        let Some(store) = store() else {
            done(false);
            return;
        };
        let done = Mutex::new(Some(done));
        // The block holds the store until the system lets the block go, after calling it.
        let keep = store.clone();
        let block = block2::RcBlock::new(move |granted: Bool, _error: Id| {
            let _store = &keep;
            if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
                done(granted.as_bool());
            }
        });
        // SAFETY: the store copies the block and calls it once, on a queue of its own.
        unsafe {
            let _: () = msg_send![&*store, requestAccessForEntityType: CONTACTS, completionHandler: &*block];
        }
    }

    pub(super) fn picture(address: &str) -> Option<Vec<u8>> {
        objc2::rc::autoreleasepool(|_| {
            let address = ns(address);
            let store = store()?;
            if address.is_null() {
                return None;
            }
            // SAFETY: the key constants are NSStrings the framework exports for the life of the
            // process.
            let keys: [Id; 2] = unsafe { [CNContactThumbnailImageDataKey as Id, CNContactImageDataAvailableKey as Id] };
            // SAFETY: CNContact's predicate factory, NSArray's, and the store's fetch, which any
            // thread but the main one should make; the error out-pointer starts nil. Every object
            // is autoreleased into this pool or owned by `store`, and the picture's bytes are
            // copied out of its NSData before the pool drains.
            unsafe {
                let predicate: Id = msg_send![class!(CNContact), predicateForContactsMatchingEmailAddress: address];
                let fetch: Id = msg_send![class!(NSArray), arrayWithObjects: keys.as_ptr(), count: keys.len()];
                if predicate.is_null() || fetch.is_null() {
                    return None;
                }
                let mut error: Id = std::ptr::null_mut();
                let found: Id = msg_send![&*store, unifiedContactsMatchingPredicate: predicate, keysToFetch: fetch, error: &mut error];
                if found.is_null() {
                    return None;
                }
                let n: usize = msg_send![found, count];
                for i in 0..n {
                    let contact: Id = msg_send![found, objectAtIndex: i];
                    let data: Id = msg_send![contact, thumbnailImageData];
                    if data.is_null() {
                        continue;
                    }
                    let len: usize = msg_send![data, length];
                    let bytes: *const c_void = msg_send![data, bytes];
                    if len > 0 && !bytes.is_null() {
                        return Some(std::slice::from_raw_parts(bytes.cast::<u8>(), len).to_vec());
                    }
                }
                None
            }
        })
    }
}
