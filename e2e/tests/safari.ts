/** Drives Safari in the iPhone simulator, with the few functions of Playwright's Page that the tests need. */
import { execFileSync, spawn } from "node:child_process";
import { setTimeout as pause } from "node:timers/promises";

const port = 4444;
type Inside<T, A> = (argument: A) => T;

export class Safari {
  private constructor(private session: string) {}

  static async open(phone: string) {
    const driver = spawn("safaridriver", ["--port", String(port)], { stdio: "inherit" });
    process.on("exit", () => driver.kill());
    const wanted = {
      browserName: "Safari", platformName: "iOS", "safari:useSimulator": true, "safari:deviceType": "iPhone", "safari:deviceName": phone,
    };
    for (let tries = 1; ; tries++) {
      try {
        const { sessionId } = await ask<{ sessionId: string }>("POST", "/session", { capabilities: { alwaysMatch: wanted } });
        const page = new Safari(sessionId);
        await page.command("POST", "/timeouts", { script: 60_000, pageLoad: 60_000 });
        return page;
      } catch (error) {
        console.log(`      no Safari yet: ${error}`);
        if (tries === 5) throw error;
        await pause(5000);
      }
    }
  }

  private command<T>(method: string, path: string, body: object = {}) {
    return ask<T>(method, `/session/${this.session}${path}`, body);
  }

  goto = (address: string) => this.command("POST", "/url", { url: address });
  close = () => this.command("DELETE", "");
  waitForTimeout = (milliseconds: number) => pause(milliseconds);

  evaluate<T, A>(inside: Inside<T, A>, argument?: A) {
    return this.run<Awaited<T>>(`(${inside})(arguments[0])`, argument);
  }

  /** Waits for promises too, which Safari doesn't do by itself. */
  private async run<T>(call: string, ...args: unknown[]) {
    const script = `
      const done = arguments[arguments.length - 1];
      const run = async () => ${call};
      run().then((value) => done({ value }), (error) => done({ error: String(error) }));`;
    const { value, error } = await this.command<{ value: T; error?: string }>("POST", "/execute/async", {
      script, args: args.map((argument) => argument ?? null),
    });
    if (error) throw new Error(error);
    return value;
  }

  /** Tells whatever was tapped last that the keyboard on the screen typed this. */
  async type(text: string) {
    await this.run(
      `document.activeElement.dispatchEvent(
        new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText", data: arguments[0] }))`,
      text,
    );
  }

  locator(path: string) {
    const find = async () => Object.values(await this.command<Record<string, string>>("POST", "/element", using(path)))[0];
    return {
      evaluate: <T, A>(inside: (element: never, argument: A) => T, argument?: A) =>
        this.run<Awaited<T>>(`(${inside})(document.querySelector(arguments[0]), arguments[1])`, path, argument),
      click: async () => this.command("POST", `/element/${await find()}/click`),
      fill: async (text: string) => {
        const element = await find();
        await this.command("POST", `/element/${element}/click`);
        await this.command("POST", `/element/${element}/value`, { text });
        await pause(500);
        if ((await this.command("GET", `/element/${element}/property/value`)) === text) return;
        // Key presses don't always arrive in the simulator.
        console.log("      the keyboard didn't work, so the text is filled in");
        await this.run(
          `{
            const field = document.activeElement;
            field.value = arguments[0];
            field.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText" }));
          }`,
          text,
        );
      },
    };
  }

  async waitForFunction(inside: () => unknown, _?: undefined, { timeout = 30_000 } = {}) {
    for (const end = Date.now() + timeout; ; await pause(200)) {
      if (await this.evaluate(inside)) return;
      if (Date.now() > end) throw new Error(`This never became true: ${inside}`);
    }
  }

  /** The whole screen, with what Safari itself shows. */
  async screenshot({ path }: { path: string }) {
    execFileSync("xcrun", ["simctl", "io", "booted", "screenshot", path], { stdio: "ignore" });
  }
}

const using = (path: string) => (path.startsWith("xpath=") ? { using: "xpath", value: path.slice(6) } : { using: "css selector", value: path });

async function ask<T>(method: string, path: string, body?: object): Promise<T> {
  const response = await fetch(`http://127.0.0.1:${port}${path}`, { method, body: method === "POST" ? JSON.stringify(body) : undefined });
  const { value } = (await response.json()) as { value: T & { error?: string; message?: string } };
  if (!response.ok) throw new Error(`${path}: ${value.error}: ${value.message}`);
  return value;
}
