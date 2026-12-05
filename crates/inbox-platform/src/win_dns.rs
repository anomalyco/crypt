//! Ask the Windows DNS Client (system DNS policy, cache, adapters and TCP retries).
use std::ffi::{CStr, CString};
use windows::Win32::Foundation::{DNS_ERROR_RCODE_NAME_ERROR, DNS_INFO_NO_RECORDS, ERROR_SUCCESS};
use windows::Win32::NetworkManagement::Dns::*;
use windows::core::PCSTR;

pub enum MailDnsRecord {
    Mx(u16, String),
    Srv(u16, u16, u16, String),
}

struct RecordList(*mut DNS_RECORDA);

impl Drop for RecordList {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: only DnsQuery_UTF8 sets this pointer, and the list has one owner.
            unsafe { DnsFree(Some(self.0.cast()), DnsFreeRecordList) };
        }
    }
}

pub fn mail_dns(name: &str, ty: u16) -> std::io::Result<Vec<MailDnsRecord>> {
    let name = CString::new(name)?;
    let mut records = RecordList(std::ptr::null_mut());
    // SAFETY: name is NUL-terminated, and records holds the writable out-pointer.
    let status = unsafe { DnsQuery_UTF8(PCSTR(name.as_ptr().cast()), DNS_TYPE(ty), DNS_QUERY_TREAT_AS_FQDN, None, &mut records.0, None) };
    if status == DNS_ERROR_RCODE_NAME_ERROR || status.0 == DNS_INFO_NO_RECORDS as u32 {
        return Ok(vec![]);
    }
    if status != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(status.0 as i32));
    }
    let mut out = Vec::new();
    let mut current = records.0;
    // SAFETY: the successful query returned a linked list owned by records. wType selects the
    // active union member. DnsQuery_UTF8 returns NUL-terminated UTF-8 target names.
    unsafe {
        while let Some(rr) = current.as_ref() {
            if rr.wType == ty && rr.Flags.DW & 3 == DnsSectionAnswer.0 as u32 {
                match DNS_TYPE(ty) {
                    DNS_TYPE_MX => {
                        let mx = rr.Data.MX;
                        if !mx.pNameExchange.is_null() {
                            out.push(MailDnsRecord::Mx(mx.wPreference, CStr::from_ptr(mx.pNameExchange.as_ptr().cast()).to_string_lossy().into_owned()));
                        }
                    }
                    DNS_TYPE_SRV => {
                        let srv = rr.Data.SRV;
                        if !srv.pNameTarget.is_null() {
                            out.push(MailDnsRecord::Srv(srv.wPriority, srv.wWeight, srv.wPort, CStr::from_ptr(srv.pNameTarget.as_ptr().cast()).to_string_lossy().into_owned()));
                        }
                    }
                    _ => {}
                }
            }
            current = rr.pNext;
        }
    }
    Ok(out)
}
