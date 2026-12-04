import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readdir } from "node:fs/promises";
import { join } from "node:path";
import { projectPaths, startSite, type TestSite } from "./server";

let site: TestSite;
beforeAll(async () => { site = await startSite(); }, 15_000);
afterAll(async () => { await site?.stop(); });

describe("native tsc.hk site", () => {
  test("GET / preserves the showcase, semantics and WASM hooks", async () => {
    const response = await site.request("/");
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toContain("text/html");
    const html = await response.text();
    for (const content of [
      "Software Corporation (Hong Kong)", "crepuscularity", "telekinesis",
      'href="/projects/telekinesis/"', 'href="/contact/"', 'id="catalog"',
      "All 28 projects", 'id="background"', 'aria-hidden="true"',
      "Software Corporation (Hong Kong) — tsc.hk", '<html lang="en"',
      '<main id="main"', 'href="/studio.css"', "/pkg/tsc_hk_runtime.js",
      "/pkg/tsc_hk_runtime_bg.wasm",
    ]) expect(html).toContain(content);
    expect(html).toMatch(/<h1\b[^>]*id="scene-title"[^>]*class="sr-only"/);
    expect(html.match(/<h1\b/g)).toHaveLength(1);
    expect(html.match(/<!DOCTYPE html>/gi)).toHaveLength(1);
    expect(html).not.toContain("unocss.js");
    expect(html).not.toContain('addEventListener("load"');
    expect(html).toContain('id="tsc-heading"');
    expect(html).not.toContain("brand-symbol");
    expect(html).not.toContain("⌘");
  });

  test.each(["/llms.txt", "/llms-full.txt"])(
    "%s exposes all 28 catalog projects", async (path) => {
      const response = await site.request(path);
      expect(response.status).toBe(200);
      expect(response.headers.get("content-type")).toContain("text/");
      const text = await response.text();
      expect(text.match(/^Site page:/gm)).toHaveLength(28);
      for (const project of projectPaths) expect(text).toContain(`https://tsc.hk${project}`);
    },
  );

  test("all 28 catalog projects and supporting pages are accessible", async () => {
    expect(new Set(projectPaths).size).toBe(28);
    const home = await (await site.request("/")).text();
    for (const path of [...projectPaths, "/about/", "/contact/"]) {
      expect(home).toContain(`href="${path}"`);
      const response = await site.request(path);
      expect(response.status).toBe(200);
      const html = await response.text();
      expect(html).toContain(`rel="canonical" href="https://tsc.hk${path}"`);
      expect(html.match(/<h1\b/g)).toHaveLength(1);
      expect(html).toContain('id="catalog"');
    }
    expect((await site.request("/projects/not-a-project/")).status).toBe(404);
  });

  test("serves upstream shaders, notices, styles and generated WASM glue", async () => {
    const files = await readdir(join(import.meta.dir, "../public/background"));
    const shaders = files.filter((name) => /\.(vert|frag|glsl)$/.test(name));
    expect(shaders.sort()).toEqual(["fragment.glsl", "vertex.glsl"]);
    for (const name of shaders) {
      const response = await site.request(`/background/${name}`);
      expect(response.status).toBe(200);
      expect(response.headers.get("content-type")).toMatch(/^(text\/plain|text\/x-glsl|application\/x-glsl)/);
      expect(response.headers.get("x-content-type-options")).toBe("nosniff");
      const shader = await response.text();
      expect(shader).toContain("void main");
      expect(shader).not.toContain("<!DOCTYPE html>");
    }
    for (const [path, mime] of [
      ["/background/NOTICE.md", "text/"], ["/studio.css", "text/css"],
      ["/site.css", "text/css"], ["/pkg/tsc_hk_runtime.js", "javascript"],
      ["/pkg/tsc_hk_runtime_bg.wasm", "application/wasm"],
      ["/agent.md", "text/"], ["/project-sources.md", "text/"],
    ]) {
      const response = await site.request(path);
      expect(response.status).toBe(200);
      expect(response.headers.get("content-type")).toContain(mime);
      expect(response.headers.get("x-content-type-options")).toBe("nosniff");
      expect((await response.arrayBuffer()).byteLength).toBeGreaterThan(100);
    }
    const wasm = new Uint8Array(await (await site.request("/pkg/tsc_hk_runtime_bg.wasm")).arrayBuffer());
    expect([...wasm.slice(0, 8)]).toEqual([0, 97, 115, 109, 1, 0, 0, 0]);
    const glue = await (await site.request("/pkg/tsc_hk_runtime.js")).text();
    expect(glue).toContain("export");
    expect(glue).toContain("WebAssembly");
    expect(glue).not.toContain("<!DOCTYPE html>");
    expect(glue).not.toContain("/background/background.js");
    expect((await site.request("/background/background.js")).status).toBe(404);
    expect(await (await site.request("/studio.css")).text()).toContain(".sr-only");
  });
});

describe("native AI boundary without provider credentials", () => {
  test.each([{}, { question: "" }, { question: "   " }, { question: "x".repeat(1001) }, { question: 42 }, { question: "hello", extra: true }])(
    "rejects invalid questions: %j", async (body) => {
      const response = await site.request("/api/ask", {
        method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body),
      });
      expect(response.status).toBe(400);
      expect(await response.json()).toHaveProperty("error");
    },
  );

  test.each(["{", "null", "[]"])("rejects malformed JSON or non-object payload %s", async (body) => {
    const response = await site.request("/api/ask", {
      method: "POST", headers: { "content-type": "application/json" }, body,
    });
    expect(response.status).toBe(400);
    expect(await response.json()).toHaveProperty("error");
  });

  test("rejects a non-JSON content type", async () => {
    const response = await site.request("/api/ask", {
      method: "POST", headers: { "content-type": "text/plain" }, body: '{"question":"hello"}',
    });
    expect(response.status).toBe(400);
    expect(await response.json()).toHaveProperty("error");
  });

  test("enforces the 8 KiB request-body limit before question validation", async () => {
    const response = await site.request("/api/ask", {
      method: "POST", headers: { "content-type": "application/json" },
      body: JSON.stringify({ question: "x".repeat(9000) }),
    });
    expect(response.status).toBe(413);
    expect(await response.json()).toHaveProperty("error");
  });

  test.each(["What is telekinesis?", "x".repeat(1000), "界".repeat(1000)])(
    "valid questions report unconfigured AI (case %#)", async (question) => {
      const response = await site.request("/api/ask", {
        method: "POST", headers: { "content-type": "application/json" },
        body: JSON.stringify({ question }),
      });
      expect(response.status).toBe(503);
      expect(await response.json()).toEqual({ error: "AI is not configured." });
    },
  );
});

describe("native crepuscularity telekinesis guide", () => {
  test("GET /telekinesis/ preserves documented facts and semantic headings", async () => {
    const response = await site.request("/telekinesis/");
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toContain("text/html");
    const html = await response.text();
    for (const content of [
      "telekinesis", "AI coding agent CLI + TUI. Powered by the rotary (rx4) harness engine and crepuscularity-tui.",
      "minimal, fast, typed event boundary", "rotary owns the loop", "pi protocol compat layer",
      "cd ui/tui &amp;&amp; cargo build --release", "ui/tui/target/release/tk", "tk login grok",
      "CLOUD", "https://cloud.tk.tsc.hk", "cloud portal", "XAI_API_KEY=... tk",
      "https://github.com/semitechnological/telekinesis", "https://github.com/softwarecorporation/rotary",
      "MPL-2.0", "telekinesis — tsc.hk", 'id="tk-heading"', 'href="/"',
      'rel="canonical" href="https://tsc.hk/telekinesis/"', 'href="/site.css"',
    ]) expect(html).toContain(content);
    expect(html).not.toContain("style=");
    expect(html).not.toContain("opacity:0");
    expect(html).not.toContain("unocss.js");
    expect(html.match(/<!DOCTYPE html>/gi)).toHaveLength(1);
    expect(html).toContain('<html lang="en"');
    expect(html).toMatch(/<main\b/);
    expect(html).toMatch(/<h1\b(?=[^>]*\bid="tk-heading")(?=[^>]*\bclass="[^"]*\btext-lg\b)[^>]*>/);
    expect(html.match(/<h1\b/g)).toHaveLength(1);
    expect(html.match(/<h2\b/g)).toHaveLength(4);
    const headings = [...html.matchAll(/<h2\b[^>]*>([\s\S]*?)<\/h2>/g)]
      .map((match) => match[1].replace(/<[^>]*>/g, "").trim());
    expect(headings).toEqual(["BUILD", "RUN", "CLOUD", "SOURCE"]);
  });

  test("served CSS covers every guide utility and interactive link style", async () => {
    const html = await (await site.request("/telekinesis/")).text();
    const css = await (await site.request("/site.css")).text();
    const classes = new Set([...html.matchAll(/\bclass="([^"]+)"/g)]
      .flatMap((match) => match[1].split(/\s+/)));
    expect(classes.size).toBeGreaterThan(0);
    for (const token of classes) {
      if (["group", "con", "name", "desc"].includes(token)) continue;
      expect(css).toContain(`.${token.replaceAll(":", "\\:")}`);
    }
    expect(css).toContain(":focus-visible");
    expect(css).toContain("prefers-reduced-motion");
  });
});
