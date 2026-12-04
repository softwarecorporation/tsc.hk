import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { projectPaths, startSite, type TestSite } from "./server";

let site: TestSite;
beforeAll(async () => { site = await startSite(); }, 15_000);
afterAll(async () => { await site?.stop(); });

describe("rendered metadata", () => {
  test.each(["/", "/telekinesis/", ...projectPaths, "/about/", "/contact/"])(
    "%s has consistent social metadata and factual structured data", async (path) => {
      const response = await site.request(path);
      expect(response.status).toBe(200);
      const html = await response.text();
      const meta = new Map<string, string>();
      let title = "";
      const canonicals: string[] = [];
      let json = "";
      let jsonScripts = 0;
      await new HTMLRewriter()
        .on("title", { text(chunk) { title += chunk.text; } })
        .on("meta", { element(element) {
          const key = element.getAttribute("name") ?? element.getAttribute("property");
          const value = element.getAttribute("content");
          if (key && value) meta.set(key, value);
        } })
        .on('link[rel="canonical"]', { element(element) {
          const href = element.getAttribute("href");
          if (href !== null) canonicals.push(href);
        } })
        .on('script[type="application/ld+json"]', {
          element() { jsonScripts++; },
          text(chunk) { json += chunk.text; },
        })
        .transform(new Response(html)).text();
      const url = `https://tsc.hk${path}`;
      expect(title.length).toBeGreaterThan(0);
      if (path === "/") expect(title).toBe("Software Corporation (Hong Kong) — tsc.hk");
      if (path === "/telekinesis/") expect(title).toBe("telekinesis — tsc.hk");
      expect(canonicals).toEqual([url]);
      expect(meta.get("description")?.length).toBeGreaterThan(0);
      expect(meta.get("og:url")).toBe(url);
      expect(meta.get("og:title")).toBe(title);
      expect(meta.get("twitter:title")).toBe(title);
      expect(meta.get("og:description")).toBe(meta.get("description"));
      expect(meta.get("twitter:description")).toBe(meta.get("description"));
      expect(meta.get("twitter:card")).toBe("summary");
      expect(jsonScripts).toBe(1);
      const structured: unknown = JSON.parse(json);
      expect(structured).toMatchObject({
        "@context": "https://schema.org",
        "@graph": [
          { "@type": "Organization", name: "Software Corporation (Hong Kong)", url: "https://tsc.hk/" },
          { "@type": "WebSite", url: "https://tsc.hk/" },
          { "@type": "WebPage", url, name: title, description: meta.get("description") },
        ],
      });
      expect(json).not.toContain("aggregateRating");
      expect(json).not.toContain("postalAddress");
      expect(json).not.toContain("<script");
    },
  );

  test("untrusted query data cannot alter metadata or escape into scripts", async () => {
    const value = '<tag> & "quote" </script><script>alert(1)</script>';
    for (const path of ["/", "/telekinesis/", "/projects/telekinesis/"]) {
      const clean = await (await site.request(path)).text();
      const queried = await (await site.request(`${path}?title=${encodeURIComponent(value)}&description=${encodeURIComponent(value)}`)).text();
      expect(queried).toBe(clean);
      expect(queried).not.toContain(value);
    }
  });
});

describe("crawlable URLs and errors", () => {
  test.each([
    ["/index.html?ref=bookmark", "/?ref=bookmark"],
    ["/telekinesis?ref=bookmark", "/telekinesis/?ref=bookmark"],
    ["/telekinesis/index.html?ref=a%2Fb&ref=c", "/telekinesis/?ref=a%2Fb&ref=c"],
  ])("redirects legacy entry %s without losing query parameters", async (path, target) => {
    for (const method of ["GET", "HEAD"]) {
      const response = await site.request(path, { method });
      expect(response.status).toBe(308);
      expect(response.headers.get("location")).toBe(target);
      expect(await response.text()).toBe("");
    }
  });

  test.each(["/not-a-real-page?value=untrusted", "/projects/not-a-project/", "/missing.css"])(
    "%s is a noindex HTML 404 without reflected input or homepage metadata", async (path) => {
      const response = await site.request(path);
      expect(response.status).toBe(404);
      expect(response.headers.get("content-type")).toContain("text/html");
      expect(response.headers.get("x-robots-tag")).toBe("noindex");
      const html = await response.text();
      expect(html).toContain("Page not found");
      expect(html).toContain('href="/"');
      expect(html).not.toContain("untrusted");
      expect(html).not.toContain("not-a-project");
      expect(html).not.toContain('rel="canonical"');
    },
  );

  test("sitemap lists only final canonical URLs and robots advertises it", async () => {
    const response = await site.request("/sitemap.xml");
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/xml; charset=utf-8");
    const xml = await response.text();
    expect([...xml.matchAll(/<loc>(.*?)<\/loc>/g)].map((match) => match[1]).sort()).toEqual(
      ["/", "/about/", "/contact/", "/telekinesis/", ...projectPaths]
        .map((path) => `https://tsc.hk${path}`).sort(),
    );
    expect(xml).not.toContain("<lastmod>");
    const robotsResponse = await site.request("/robots.txt");
    expect(robotsResponse.status).toBe(200);
    const robots = await robotsResponse.text();
    expect(robots).toContain("Allow: /");
    expect(robots).toContain("Sitemap: https://tsc.hk/sitemap.xml");
  });

  test.each([
    "/", "/telekinesis/", "/about/", "/contact/", ...projectPaths,
    "/missing", "/sitemap.xml", "/llms.txt", "/llms-full.txt", "/agent.md",
    "/studio.css", "/site.css", "/pkg/tsc_hk_runtime.js", "/pkg/tsc_hk_runtime_bg.wasm",
  ])("HEAD %s preserves GET status and headers with no body", async (path) => {
    const get = await site.request(path);
    const head = await site.request(path, { method: "HEAD" });
    expect(head.status).toBe(get.status);
    for (const header of ["content-type", "content-length", "x-content-type-options", "x-robots-tag"]) {
      expect(head.headers.get(header)).toBe(get.headers.get(header));
    }
    expect(await head.text()).toBe("");
    await get.arrayBuffer();
  });

  test.each(["/", "/telekinesis/", "/telekinesis", "/projects/telekinesis/", "/studio.css", "/sitemap.xml"])(
    "non-read methods on %s return 405 rather than rendering or redirecting", async (path) => {
      for (const method of ["POST", "PUT", "DELETE"]) {
        const response = await site.request(path, { method });
        expect(response.status).toBe(405);
        expect(response.headers.get("allow")?.split(/\s*,\s*/).sort()).toEqual(["GET", "HEAD"]);
        expect(response.headers.get("location")).toBeNull();
      }
    },
  );

  test.each(["GET", "HEAD", "PUT", "DELETE"])("%s /api/ask only allows POST", async (method) => {
    const response = await site.request("/api/ask", { method });
    expect(response.status).toBe(405);
    expect(response.headers.get("allow")).toBe("POST");
    if (method === "HEAD") expect(await response.text()).toBe("");
  });

  test.each(["/%2e%2e/Cargo.toml", "/%2e%2e%2fCargo.toml", "/.git/config", "/site/src/main.rs"])(
    "does not expose repository files through %s", async (path) => {
      const response = await site.request(path);
      expect(response.status).toBe(404);
      expect(await response.text()).not.toContain("[package]");
    },
  );

  test("public-root containment rejects escaping symlinks and malformed paths without hiding safe assets", async () => {
    const scratch = join(import.meta.dir, "../.amp/in/orb-backup");
    await mkdir(scratch, { recursive: true });
    const fixture = await mkdtemp(join(scratch, "static-contract-"));
    const publicDir = join(fixture, "public");
    let isolated: TestSite | undefined;
    try {
      await mkdir(join(publicDir, ".well-known"), { recursive: true });
      await writeFile(join(fixture, "outside.txt"), "OUTSIDE-SENTINEL");
      await writeFile(join(publicDir, "hello world.txt"), "Safe asset: 世界");
      await writeFile(join(publicDir, ".env"), "HIDDEN-SENTINEL");
      await writeFile(join(publicDir, "bad%ZZ.txt"), "MALFORMED-SENTINEL");
      await writeFile(join(publicDir, ".well-known/security.txt"), "Public security contact");
      await writeFile(join(publicDir, "llms.txt"), "STALE-CATALOG");
      await symlink("hello world.txt", join(publicDir, "alias.txt"));
      await symlink("../outside.txt", join(publicDir, "escape.txt"));
      isolated = await startSite({ publicDir });
      for (const path of ["/hello%20world.txt", "/alias.txt"]) {
        const response = await isolated.request(path);
        expect(response.status).toBe(200);
        expect(await response.text()).toBe("Safe asset: 世界");
      }
      for (const path of ["/escape.txt", "/.env", "/bad%ZZ.txt", "/hello%2Fworld.txt", "/hello%5Cworld.txt", "/%00.txt"]) {
        const response = await isolated.request(path);
        expect(response.status).toBe(404);
        const body = await response.text();
        expect(body).not.toContain("SENTINEL");
      }
      expect(await (await isolated.request("/.well-known/security.txt")).text()).toBe("Public security contact");
      const catalog = await (await isolated.request("/llms.txt")).text();
      expect(catalog).not.toContain("STALE-CATALOG");
      expect(catalog.match(/^Site page:/gm)).toHaveLength(28);
    } finally {
      await isolated?.stop();
      await rm(fixture, { recursive: true, force: true });
    }
  });
});
