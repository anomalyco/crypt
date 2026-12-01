pub use inbox_api::trackers::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_manage_pixel_is_a_tracking_picture() {
        let found = in_message(r#"<img src="https://us1.list-manage.com/track/open.php?u=1&id=2" width="1" height="1">"#);
        assert_eq!(found.pictures, ["https://us1.list-manage.com/track/open.php?u=1&id=2"]);
        assert_eq!(found.services, 1);
    }

    #[test]
    fn a_one_by_one_picture_is_a_tracking_picture_wherever_it_is_served_from() {
        let found = in_message(r#"<img width="1" height="1" src="https://open.mailtrack.example/o/abc.gif" alt="">"#);
        assert_eq!(found.pictures, ["https://open.mailtrack.example/o/abc.gif"]);
    }

    #[test]
    fn a_picture_of_a_size_is_not_one() {
        let found = in_message(r#"<img src="https://cdn.shop.example/logo.png" width="120" height="40">"#);
        assert!(found.pictures.is_empty());
        assert_eq!(found.services, 0);
    }

    #[test]
    fn a_hidden_picture_is_a_tracking_picture() {
        let found = in_message(r#"<img style="display:none" src="https://x.example/p.gif">"#);
        assert_eq!(found.pictures, ["https://x.example/p.gif"]);
    }

    #[test]
    fn a_known_tracking_address_is_one_whatever_its_size() {
        let found = in_message(r#"<img src='https://x.sendgrid.net/wf/open?upn=abc'>"#);
        assert_eq!(found.pictures, ["https://x.sendgrid.net/wf/open?upn=abc"]);
    }

    #[test]
    fn a_picture_is_kept_as_decoded() {
        let found = in_message(r#"<img src="https://us1.list-manage.com/track/open.php?u=1&amp;id=2" width=1 height=1>"#);
        assert_eq!(found.pictures, ["https://us1.list-manage.com/track/open.php?u=1&id=2"]);
    }

    #[test]
    fn a_picture_twice_is_kept_once() {
        let pixel = r#"<img src="https://x.sendgrid.net/wf/open?upn=abc">"#;
        let found = in_message(&format!("{pixel}{pixel}"));
        assert_eq!(found.pictures, ["https://x.sendgrid.net/wf/open?upn=abc"]);
        assert_eq!(found.services, 1);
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
    fn services_are_counted_across_pictures_and_links() {
        let html = r#"<img src="https://us1.list-manage.com/track/open.php?u=1&id=2"><a href="https://www.google.com/url?q=https%3A%2F%2Fa.example">one</a><a href="https://www.google.com/url?q=https%3A%2F%2Fa.example">two</a>"#;
        let found = in_message(html);
        assert_eq!(found.pictures.len(), 1);
        assert_eq!(found.services, 2);
    }

    #[test]
    fn hostile_html_is_read_without_panicking() {
        let endless = "<img".repeat(1 << 18);
        assert!(in_message(&endless).pictures.is_empty());
        let mut many = String::from("<img");
        for n in 0..10_000 {
            many.push_str(&format!(" a{n}=\"v\""));
        }
        many.push('>');
        assert!(in_message(&many).pictures.is_empty());
        let wide = r#"<img alt="é—ü" src="https://x.example/é—ü.png" style="width:1px; height:1px;">"#;
        assert_eq!(in_message(wide).pictures, ["https://x.example/é—ü.png"]);
    }

    #[test]
    fn a_start_tag_that_never_ends_is_read_once() {
        for html in ["<img ".repeat(40_000), "<a ".repeat(40_000)] {
            let found = in_message(&html);
            assert!(found.pictures.is_empty());
            assert_eq!(found.services, 0);
        }
    }
}
