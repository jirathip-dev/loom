use crate::film::{Film, Shot, Take};

const STYLE: &str = "body{margin:0;padding:1.5rem;background:#16181c;color:#e8e8e6;font:16px/1.45 system-ui,sans-serif}main{display:grid;gap:1.5rem;grid-template-columns:repeat(auto-fill,minmax(16rem,1fr))}figure{margin:0}img{display:block;width:100%;height:auto;border-radius:4px}figcaption p{margin:.4rem 0 0}.when{color:#a3a7ad}";

fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => plain.push_str("&amp;"),
            '<' => plain.push_str("&lt;"),
            '>' => plain.push_str("&gt;"),
            '"' => plain.push_str("&quot;"),
            _ => plain.push(letter),
        }
    }
    plain
}

impl<W> Film<W> {
    /// The storyboard as a web page: each shot's still, the image `<id>.png` beside the page, over when it is, what is seen and what is heard.
    #[must_use]
    pub fn page(&self, name: &str) -> String {
        let name = plain(name);
        let (width, height) = self.size();
        let figure = |(take, shot): (Take, &Shot<W>)| {
            let [from, to] = [take.starts, take.starts + take.frames].map(|edge| self.second(edge));
            let id = &shot.id;
            let says = [("Picture", &shot.picture), ("Sound", &shot.sound)].map(|(what, text)| {
                if text.is_empty() {
                    String::new()
                } else {
                    format!("<p><b>{what}</b> {}</p>", plain(text))
                }
            });
            let says = says.concat();
            format!(
                "<figure><img src=\"{id}.png\" width=\"{width}\" height=\"{height}\" alt=\"{id}\"><figcaption><p><b>{id}</b> <span class=\"when\">{from:.1} to {to:.1} s</span></p>{says}</figcaption></figure>\n"
            )
        };
        let shots: Vec<String> = self.takes().zip(self.shots()).map(figure).collect();
        let shots = shots.concat();
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{name}</title>\n<style>{STYLE}</style>\n<h1>{name}</h1>\n<main>\n{shots}</main>\n</html>\n"
        )
    }
}
