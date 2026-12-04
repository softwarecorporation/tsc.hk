use crepuscularity_core::context::TemplateContext;
use crepuscularity_web::render_template_to_html_with_ssr;

use crate::projects::PROJECTS;

const TEMPLATE: &str = include_str!("../../studio.crepus");
const FEATURED: &[&str] = &[
    "crepuscularity",
    "moonshine",
    "telekinesis",
    "alpenglow",
    "inauguration",
    "equilibrium",
];

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn page(slug: &str) -> Result<String, String> {
    let position = PROJECTS.iter().position(|p| p.slug == slug);
    if !slug.is_empty() && slug != "about" && slug != "contact" && position.is_none() {
        return Err("Project not found".into());
    }
    let project = position.map(|i| &PROJECTS[i]);
    let mut context = TemplateContext::new();
    let is_home = slug.is_empty();
    context
        .set("is_home", is_home)
        .set("is_project", project.is_some())
        .set("is_about", slug == "about")
        .set("is_contact", slug == "contact")
        .set(
            "about_current",
            if slug == "about" { "page" } else { "false" },
        )
        .set(
            "contact_current",
            if slug == "contact" { "page" } else { "false" },
        )
        .set("count", PROJECTS.len() as i64)
        .set("home_current", if is_home { "page" } else { "false" });
    let (title, subtitle, panel_title, description, eyebrow) = if let Some(p) = project {
        (
            p.name,
            p.family,
            p.name,
            p.summary,
            "Software Corporation / Project",
        )
    } else if slug == "about" {
        ("Software Corporation (Hong Kong)", "Software Corporation (Hong Kong)", "About TSC.",
         "We build systems software, runtimes, developer tools and experimental computing platforms. From a UI template to an operating system, the work is in the open.", "The corporation / Hong Kong")
    } else if slug == "contact" {
        (
            "Let's talk software.",
            "Questions, ideas, or something worth building.",
            "Say hello.",
            "Ask about the projects, find the right starting point, or write to us directly.",
            "The corporation / Contact",
        )
    } else {
        ("Software Corporation (Hong Kong)", "Independent research & development. Hong Kong.", "Software Corporation (Hong Kong)",
         "Interfaces, agents, compilers, operating systems. We build the tools we want to exist, and the foundations they stand on.", "Software Corporation (Hong Kong)")
    };
    context
        .set("title", title)
        .set("subtitle", subtitle)
        .set("panel_title", panel_title)
        .set(
            "contact_path",
            if slug == "contact" {
                "/about/"
            } else {
                "/contact/"
            },
        )
        .set(
            "contact_label",
            if slug == "contact" {
                "Back to the sky"
            } else {
                "Say hello"
            },
        )
        .set("description", description)
        .set("eyebrow", eyebrow)
        .set("name", project.map_or("", |p| p.name))
        .set("family", project.map_or("", |p| p.family))
        .set("status", project.map_or("", |p| p.status))
        .set("url", project.map_or("", |p| p.url))
        .set(
            "number",
            position.map_or("Est. Hong Kong".into(), |i| {
                format!("{:02} / {:02}", i + 1, PROJECTS.len())
            }),
        )
        .set(
            "sequence",
            if is_home {
                "Browse the work"
            } else {
                "Keep looking"
            },
        );
    let mut sequence = vec!["/".to_owned()];
    sequence.extend(FEATURED.iter().map(|slug| format!("/projects/{slug}/")));
    sequence.extend(["/about/".into(), "/contact/".into()]);
    let path = if slug.is_empty() {
        "/".into()
    } else if project.is_some() {
        format!("/projects/{slug}/")
    } else {
        format!("/{slug}/")
    };
    let index = sequence.iter().position(|entry| entry == &path);
    context
        .set(
            "next",
            sequence[index.map_or(1, |i| (i + 1).min(sequence.len() - 1))].as_str(),
        )
        .set(
            "previous",
            sequence[index.map_or(0, |i| i.saturating_sub(1))].as_str(),
        );
    let entries: Vec<TemplateContext> = PROJECTS
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut row = TemplateContext::new();
            row.set("slug", p.slug)
                .set("name", p.name)
                .set("family", p.family)
                .set("summary", p.summary)
                .set("path", format!("/projects/{}/", p.slug))
                .set("number", format!("{:02}", i + 1))
                .set("current", if p.slug == slug { "page" } else { "false" })
                .set(
                    "mark",
                    match p.family {
                        "Agents" => "↗",
                        "Systems" => "⌁",
                        "Interfaces" => "◫",
                        "Compilers" => "⇄",
                        _ => "◇",
                    },
                );
            row
        })
        .collect();
    let featured: Vec<TemplateContext> = FEATURED
        .iter()
        .enumerate()
        .filter_map(|(group_index, slug)| {
            PROJECTS.iter().position(|p| p.slug == *slug).map(|i| {
                let mut row = entries[i].clone();
                row.set("starts_group", group_index == 3);
                row
            })
        })
        .collect();
    context.set("featured", featured).set("projects", entries);
    let body =
        render_template_to_html_with_ssr(TEMPLATE, &context, false).map_err(|e| e.to_string())?;
    let path = if slug.is_empty() {
        "/".into()
    } else if project.is_some() {
        format!("/projects/{slug}/")
    } else {
        format!("/{slug}/")
    };
    let page_title = if is_home {
        "Software Corporation (Hong Kong) — tsc.hk".into()
    } else {
        format!("{} — tsc.hk", panel_title)
    };
    Ok(document(
        &page_title,
        description,
        &path,
        &body,
        Some(if is_home { "home" } else { slug }),
    ))
}

pub fn guide() -> Result<String, String> {
    let body = render_template_to_html_with_ssr(
        include_str!("../../telekinesis.crepus"),
        &TemplateContext::new(),
        false,
    )
    .map_err(|error| error.to_string())?;
    Ok(document(
        "telekinesis — tsc.hk",
        "AI coding agent CLI + TUI. Powered by the rotary (rx4) harness engine and crepuscularity-tui.",
        "/telekinesis/",
        &body,
        None,
    ))
}

fn document(title: &str, description: &str, path: &str, body: &str, scene: Option<&str>) -> String {
    let canonical = format!("https://tsc.hk{path}");
    let structured = serde_json::json!({
        "@context": "https://schema.org",
        "@graph": [
            {"@type": "Organization", "@id": "https://tsc.hk/#organization",
             "name": "Software Corporation (Hong Kong)", "url": "https://tsc.hk/",
             "sameAs": ["https://github.com/softwarecorporation", "https://x.com/tsc_hk",
                        "https://instagram.com/thesoftwarecompanyofhongkong"]},
            {"@type": "WebSite", "@id": "https://tsc.hk/#website",
             "name": "Software Corporation (Hong Kong)", "url": "https://tsc.hk/",
             "publisher": {"@id": "https://tsc.hk/#organization"}, "inLanguage": "en"},
            {"@type": "WebPage", "@id": format!("{canonical}#webpage"), "url": canonical,
             "name": title, "description": description,
             "isPartOf": {"@id": "https://tsc.hk/#website"}, "inLanguage": "en"}
        ]
    })
    .to_string()
    .replace('<', "\\u003c");
    let title = escape(title);
    let description = escape(description);
    let canonical = escape(&canonical);
    let (stylesheet, extra_head, attributes) = match scene {
        Some(scene) => ("/studio.css", "", format!(" data-scene=\"{}\" data-path=\"{}\"", escape(scene), escape(path))),
        None => ("/site.css", "<link rel=\"preconnect\" href=\"https://fonts.googleapis.com\"><link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin><link href=\"https://fonts.googleapis.com/css2?family=Chivo+Mono&amp;display=swap\" rel=\"stylesheet\">", String::new()),
    };
    format!(
        r##"<!DOCTYPE html>
<html lang="en" data-type="software"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title><meta name="description" content="{description}"><meta name="robots" content="index,follow">
<link rel="canonical" href="{canonical}"><meta name="theme-color" content="#092729">
<meta property="og:title" content="{title}"><meta property="og:description" content="{description}"><meta property="og:type" content="website"><meta property="og:url" content="{canonical}"><meta property="og:site_name" content="Software Corporation (Hong Kong)">
<meta name="twitter:card" content="summary"><meta name="twitter:site" content="@tsc_hk"><meta name="twitter:creator" content="@tsc_hk"><meta name="twitter:title" content="{title}"><meta name="twitter:description" content="{description}"><meta name="site-kind" content="software"><meta name="page-type" content="software">
<script type="application/ld+json">{structured}</script>
<link rel="stylesheet" href="{stylesheet}">{extra_head}
<script type="module">import init from '/pkg/tsc_hk_runtime.js';init('/pkg/tsc_hk_runtime_bg.wasm').catch(()=>{{}});</script>
</head><body{attributes}>{body}</body></html>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_project_has_a_semantic_rendered_page() {
        for p in PROJECTS {
            let html = page(p.slug).unwrap();
            assert!(
                html.contains(&format!(
                    "<h1 id=\"scene-title\" class=\"sr-only\">{}</h1>",
                    escape(p.name)
                )),
                "{}",
                p.slug
            );
            assert!(html.contains(&escape(p.summary)));
            assert!(html.contains(p.url));
            assert!(html.contains("id=\"catalog\""));
        }
        assert!(page("missing-project").is_err());
    }

    #[test]
    fn metadata_cannot_escape_attributes_or_structured_data() {
        let title = "<tag> & \"quote\" </script><script>alert(1)</script>";
        let html = document(title, title, "/", "", Some("home"));
        assert!(html.contains("&lt;tag&gt; &amp; &quot;quote&quot;"));
        assert!(!html.contains(title));
        let structured = html
            .split("<script type=\"application/ld+json\">")
            .nth(1)
            .unwrap()
            .split("</script>")
            .next()
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(structured).unwrap();
        assert_eq!(value["@graph"][2]["name"], title);
    }
}
