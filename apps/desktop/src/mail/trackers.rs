pub use inbox_api::trackers::*;

/// The app's verdict on one picture, from the attributes its tag gives it (its `src` decoded
/// once and trimmed, then its width, height and style): whether the rules call it a tracker, and
/// the service that serves its address when the address has a host. A tiny or hidden picture is
/// a tracker whether or not its address parses; only a known open-tracking address needs the key.
pub fn verdict(src: &str, width: &str, height: &str, style: &str) -> inbox_html::Verdict {
    let key = inbox_html::url_key(src);
    let service = key.as_deref().and_then(|key| url::Url::parse(key).ok()).and_then(|link| link.host_str().map(registrable));
    let tracker = pixel_attributes(width, height, style) || key.as_deref().is_some_and(is_tracker);
    inbox_html::Verdict { tracker, service }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pass the reader asks, with this module's verdict.
    fn found(html: &str) -> inbox_html::Trackers {
        inbox_html::trackers(html, &verdict)
    }

    #[test]
    fn a_list_manage_pixel_is_a_tracking_picture() {
        assert_eq!(verdict("https://us1.list-manage.com/track/open.php?u=1&id=2", "", "", "").service.as_deref(), Some("list-manage.com"));
    }

    #[test]
    fn a_one_by_one_picture_is_a_tracking_picture_wherever_it_is_served_from() {
        assert_eq!(verdict("https://open.mailtrack.example/o/abc.gif", "1", "1", "").service.as_deref(), Some("mailtrack.example"));
    }

    #[test]
    fn a_picture_of_a_size_is_not_one() {
        assert!(!verdict("https://cdn.shop.example/logo.png", "120", "40", "").tracker);
    }

    #[test]
    fn a_tiny_picture_is_one_though_its_address_does_not_parse() {
        let v = verdict("not an address", "3", "3", "");
        assert!(v.tracker);
        assert!(v.service.is_none());
    }

    #[test]
    fn a_width_only_pixel_is_still_marked() {
        let found = found(r#"<img src="https://x.example/p.gif" width="1">"#);
        assert_eq!(found.pictures.len(), 1);
        assert_eq!(found.services, ["x.example"]);
    }

    #[test]
    fn a_hidden_picture_is_a_tracking_picture() {
        assert_eq!(verdict("https://x.example/p.gif", "", "", "display:none").service.as_deref(), Some("x.example"));
    }

    #[test]
    fn a_known_tracking_address_is_one_whatever_its_size() {
        assert_eq!(verdict("https://x.sendgrid.net/wf/open?upn=abc", "", "", "").service.as_deref(), Some("sendgrid.net"));
    }

    #[test]
    fn a_picture_is_read_as_decoded() {
        assert_eq!(found(r#"<img src="https://us1.list-manage.com/track/open.php?u=1&amp;id=2" width=1 height=1>"#).pictures, ["https://us1.list-manage.com/track/open.php?u=1&id=2"]);
    }

    #[test]
    fn a_picture_twice_is_kept_once() {
        let pixel = r#"<img src="https://x.sendgrid.net/wf/open?upn=abc">"#;
        let found = found(&format!("{pixel}{pixel}"));
        assert_eq!(found.pictures, ["https://x.sendgrid.net/wf/open?upn=abc"]);
        assert_eq!(found.services.len(), 1);
    }

    #[test]
    fn a_normal_picture_is_not_one() {
        // A tab inside an entity's name is no reference to a browser: the picture is the one
        // written, a normal 120 x 40 one, and neither blocked nor counted.
        let found = found("<img src=\"https://cdn.shop.example/photo.png?a=1&#\tx2E;b=2\" width=\"120\" height=\"40\">");
        assert!(found.pictures.is_empty());
        assert!(found.services.is_empty());
    }

    #[test]
    fn a_link_is_read_as_decoded() {
        assert_eq!(found(r#"<a href="https://www.google.com/url?q=https%3A%2F%2Fa.example&amp;x=1">one</a>"#).links, ["https://www.google.com/url?q=https%3A%2F%2Fa.example&x=1"]);
    }

    #[test]
    fn links_count_the_redirectors_they_go_through() {
        assert_eq!(link_services(&["https://www.google.com/url?q=https%3A%2F%2Fa.example".to_owned(), "https://example.com/".to_owned()]), ["google.com"]);
    }

    #[test]
    fn the_count_reads_a_mebibyte_where_a_character_is_whole() {
        assert_eq!(first_mib("short"), "short");
        let html = "€".repeat(400_000);
        assert_eq!(first_mib(&html).len(), FIRST_MIB - 1);
    }

    #[test]
    fn two_spellings_of_one_address_are_one_key() {
        let key = |url: &str| inbox_html::url_key(url);
        assert_eq!(key("HTTPS://X.Example.:443/a/../b/%7Euser?q=%41#f").as_deref(), Some("https://x.example/b/~user?q=A"));
        assert_eq!(key("https://x.example./a"), key("https://x.example/a"));
        assert_eq!(key("https://bücher.example/a"), key("https://xn--bcher-kva.example/a"));
        assert_eq!(key("https://x.example/%2f"), key("https://x.example/%2F"));
        // What the key leaves distinct: a path's case, its query, an escaped reserved character
        // against the character, a plain space against "+", and a user name.
        assert_ne!(key("https://x.example/a"), key("https://x.example/A"));
        assert_ne!(key("https://x.example/a?x=1"), key("https://x.example/a?x=2"));
        assert_ne!(key("https://x.example/a%2Fb"), key("https://x.example/a/b"));
        assert_ne!(key("https://x.example/a?q=a+b"), key("https://x.example/a?q=a%20b"));
        assert_ne!(key("https://u@x.example/a"), key("https://x.example/a"));
        assert_ne!(key("https://x.example/a?"), key("https://x.example/a"));
    }

    #[test]
    fn a_google_redirect_names_its_address() {
        assert_eq!(unwrap("https://www.google.com/url?q=https%3A%2F%2Fexample.com%2Fpage%3Fa%3D1&sa=D").as_deref(), Some("https://example.com/page?a=1"));
    }

    #[test]
    fn a_safelink_names_its_address() {
        assert_eq!(unwrap("https://nam12.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.org%2F&data=x").as_deref(), Some("https://example.org/"));
    }

    #[test]
    fn a_urldefense_link_names_its_address() {
        assert_eq!(unwrap("https://urldefense.com/v3/__https://example.com/a__;!!abc").as_deref(), Some("https://example.com/a"));
    }

    #[test]
    fn a_link_that_is_no_redirector_names_nothing() {
        assert_eq!(unwrap("https://accounts.example.com/reset?token=1&redirect=https%3A%2F%2Fexample.com"), None);
    }

    #[test]
    fn a_redirect_to_something_other_than_http_names_nothing() {
        assert_eq!(unwrap("https://www.google.com/url?q=javascript:alert(1)"), None);
    }

    #[test]
    fn services_are_counted_across_pictures() {
        let html = r#"<img src="https://us1.list-manage.com/track/open.php?u=1&id=2"><img src="https://x.sendgrid.net/wf/open?upn=abc">"#;
        let found = found(html);
        assert_eq!(found.pictures.len(), 2);
        assert_eq!(found.services.len(), 2);
    }

    #[test]
    fn hostile_html_is_read_without_panicking() {
        let endless = "<img".repeat(1 << 18);
        assert!(found(&endless).pictures.is_empty());
        let mut many = String::from("<img");
        for n in 0..10_000 {
            many.push_str(&format!(" a{n}=\"v\""));
        }
        many.push('>');
        assert!(found(&many).pictures.is_empty());
        let wide = r#"<img alt="é—ü" src="https://x.example/é—ü.png" style="width:1px; height:1px;">"#;
        assert_eq!(found(wide).pictures, ["https://x.example/%C3%A9%E2%80%94%C3%BC.png"]);
    }

    #[test]
    fn a_start_tag_that_never_ends_is_read_once() {
        for html in ["<img ".repeat(40_000), "<a ".repeat(40_000)] {
            let found = found(&html);
            assert!(found.pictures.is_empty());
            assert!(found.services.is_empty());
        }
    }
}
