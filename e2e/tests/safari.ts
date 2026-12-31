/** Drives Safari in the iPhone simulator, with the few functions of Playwright's Page that the tests need. */
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { setTimeout as pause } from "node:timers/promises";

const port = 4444;
type Inside<T, A> = (argument: A) => T;

export class Safari {
  private constructor(private session: string) {}

  static async open(phone: string) {
    let driver: ChildProcess | undefined;
    process.on("exit", () => driver?.kill());
    const wanted = {
      browserName: "Safari", platformName: "iOS", "safari:useSimulator": true, "safari:deviceType": "iPhone", "safari:deviceName": phone,
    };
    for (let tries = 1; ; tries++) {
      driver = spawn("safaridriver", ["--port", String(port)], { stdio: "inherit" });
      try {
        await listening();
        const { sessionId } = await ask<{ sessionId: string }>("POST", "/session", { capabilities: { alwaysMatch: wanted } });
        const page = new Safari(sessionId);
        await page.command("POST", "/timeouts", { script: 60_000, pageLoad: 60_000 });
        return page;
      } catch (error) {
        console.log(`      no Safari yet: ${error}`);
        if (tries === 5) throw error;
        // A start that took too long still holds on to Safari, so both begin again.
        const ended = driver.exitCode !== null || once(driver, "exit");
        driver.kill("SIGKILL");
        await ended;
        try {
          execFileSync("xcrun", ["simctl", "terminate", "booted", "com.apple.mobilesafari"], { stdio: "ignore" });
        } catch {
          // It wasn't running.
        }
        await pause(3000);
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

  /** Puts text where the cursor is, as the keyboard on the screen would. */
  async type(text: string) {
    await this.run(`document.execCommand("insertText", false, arguments[0])`, text);
  }

  /**
   * Safari's driver leaves the finger on the screen until the next command, and
   * a long press is no tap any more, so the finger is lifted right away.
   */
  private async press(element: string) {
    await this.command("POST", `/element/${element}/click`);
    await pause(60);
    await this.command("DELETE", "/actions");
  }

  /** Taps, and says whether the page noticed. */
  private async tap(element: string) {
    for (let tries = 1; tries <= 3; tries++) {
      await this.run(
        `{
          // A tap from before that comes late is for another element.
          window.wanted = arguments[0];
          window.tapped = false;
          addEventListener("click", (event) => (window.tapped ||= event.composedPath().includes(window.wanted)), true);
        }`,
        { [webElement]: element },
      );
      await this.press(element);
      // A busy Mac can need seconds, and tapping again too early would press a button twice.
      for (const end = Date.now() + 8000; Date.now() < end; ) {
        await pause(500);
        if (await this.run<boolean>("window.tapped")) return true;
      }
    }
    return false;
  }

  locator(path: string) {
    const find = async () => Object.values(await this.command<Record<string, string>>("POST", "/element", using(path)))[0];
    return {
      evaluate: <T, A>(inside: (element: never, argument: A) => T, argument?: A) =>
        this.run<Awaited<T>>(`(${inside})(document.querySelector(arguments[0]), arguments[1])`, path, argument),
      /** A tap that doesn't have to become a click. */
      touch: async () => this.press(await find()),
      click: async () => {
        const element = await find();
        if (await this.tap(element)) return;
        console.log(`      no tap arrived at ${path}`);
        await this.command("POST", "/execute/sync", { script: "arguments[0].click()", args: [{ [webElement]: element }] });
      },
      fill: async (text: string) => {
        const element = await find();
        await this.tap(element);
        await this.command("POST", `/element/${element}/value`, { text });
        await pause(500);
        if ((await this.command("GET", `/element/${element}/property/value`)) === text) return;
        // Key presses don't always arrive in the simulator.
        console.log("      the keyboard didn't work, so the text is filled in");
        await this.run(
          `{
            const [field, text] = arguments;
            field.value = text;
            field.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText" }));
          }`,
          { [webElement]: element },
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

/** How a page's element is written down, says the WebDriver standard. */
const webElement = "element-6066-11e4-a52e-4f735466cecf";
const using = (path: string) => (path.startsWith("xpath=") ? { using: "xpath", value: path.slice(6) } : { using: "css selector", value: path });

/** Waits until the driver answers. On a busy Mac that can take a while. */
async function listening() {
  for (const end = Date.now() + 60_000; ; await pause(500)) {
    try {
      return await ask("GET", "/status");
    } catch (error) {
      if (Date.now() > end) throw error;
    }
  }
}

async function ask<T>(method: string, path: string, body?: object): Promise<T> {
  const response = await fetch(`http://127.0.0.1:${port}${path}`, { method, body: method === "POST" ? JSON.stringify(body) : undefined });
  const { value } = (await response.json()) as { value: T & { error?: string; message?: string } };
  if (!response.ok) throw new Error(`${path}: ${value.error}: ${value.message}`);
  return value;
}
