import { join } from "node:path";

export const projectPaths = [
  "telekinesis", "apollo", "roundhouse", "nexnet", "alpenglow", "soliloquy",
  "alpenglowed", "space", "subspace", "tk-cloud", "crepuscularity", "aurorality",
  "aurora-lite", "moonshine", "inauguration", "equilibrium", "eqswift", "eqts",
  "rig", "rv8", "rotary", "zkr", "praefectus", "darash", "sdkkit", "rs-ai",
  "lyceus", "wax",
].map((slug) => `/projects/${slug}/`);

export async function startSite(options: { publicDir?: string } = {}) {
  const env: NodeJS.ProcessEnv = { ...process.env, PORT: "0", HOST: "127.0.0.1" };
  delete env.ANTHROPIC_API_KEY;
  delete env.GEMINI_API_KEY;
  delete env.OPENROUTER_API_KEY;
  delete env.TSC_RUST_PORT;
  delete env.TSC_PUBLIC_DIR;
  if (options.publicDir !== undefined) env.TSC_PUBLIC_DIR = options.publicDir;

  const application = Bun.spawn(["./site/target/debug/tsc-hk-site"], {
    cwd: join(import.meta.dir, ".."),
    env,
    stdout: "pipe",
    stderr: "inherit",
  });
  let output = "";
  const stdout = (async () => {
    const decoder = new TextDecoder();
    for await (const chunk of application.stdout) output += decoder.decode(chunk, { stream: true });
    output += decoder.decode();
  })();
  async function stop() {
    if (application.exitCode === null) application.kill();
    await application.exited;
    await stdout;
  }

  try {
    const deadline = Date.now() + 10_000;
    while (Date.now() < deadline) {
      if (application.exitCode !== null) {
        throw new Error(`Native test site exited with ${application.exitCode}: ${output}`);
      }
      const origin = output.match(/http:\/\/127\.0\.0\.1:(\d+)/)?.[0];
      if (origin) {
        const healthy = await fetch(`${origin}/health`, { signal: AbortSignal.timeout(500) })
          .then((response) => response.ok).catch(() => false);
        if (healthy) {
          return {
            request(path: string, init: RequestInit = {}) {
              return fetch(new URL(path, origin), {
                redirect: "manual", signal: AbortSignal.timeout(5_000), ...init,
              });
            },
            stop,
          };
        }
      }
      await Bun.sleep(25);
    }
    throw new Error(`Native test site did not announce a healthy ephemeral-port URL: ${output}`);
  } catch (error) {
    await stop();
    throw error;
  }
}

export type TestSite = Awaited<ReturnType<typeof startSite>>;
