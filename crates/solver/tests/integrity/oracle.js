// Runs the captured, untouched script in a fake browser described by the environment on
// stdin, sends one request per entry and prints the header the script attached to each.
// Given a second file, evaluates that in the same browser instead and prints its result.
"use strict";
const fs = require("node:fs");
const vm = require("node:vm");

const [scriptPath, capturePath] = process.argv.slice(2);
const environments = JSON.parse(fs.readFileSync(0, "utf8"));
// The members script ends a bundle that starts with other code of the page.
const bundle = fs.readFileSync(scriptPath, "utf8");
const script = bundle.slice(bundle.lastIndexOf("(function(){ function "));

async function token({ profile, page, request, seed, loaded_ms }) {
  const environment = { ...profile, ...page, ...request, seed, loaded_ms };
  let clock = environment.loaded_ms;
  let header;
  const colors = environment.system_colors;
  const canvases = [...environment.canvas_images];
  let canvasReads = 0;

  class FakeDate extends Date {
    constructor(...args) {
      super(...(args.length ? args : [clock]));
    }
    static now() {
      return clock;
    }
    getTimezoneOffset() {
      return environment.timezone_offset;
    }
  }

  class Node {}
  Object.defineProperty(Node.prototype, "textContent", { get: () => "", configurable: true });
  class Element extends Node {
    getElementsByClassName() {}
    getElementsByTagName() {}
    querySelector() {}
    querySelectorAll() {}
  }
  Object.defineProperty(Element.prototype, "innerHTML", { get: () => "", configurable: true });
  class HTMLElement extends Element {
    constructor(tag) {
      super();
      this.tag = tag;
      this.style = {};
    }
    getBoundingClientRect() {
      return { width: 120 };
    }
    getContext() {
      const noop = () => {};
      return { fillRect: noop, fillText: noop, beginPath: noop, arc: noop, stroke: noop };
    }
    toDataURL() {
      return canvases[canvasReads++ < 2 ? 0 : 1];
    }
    canPlayType() {
      return "";
    }
  }
  Object.defineProperty(HTMLElement.prototype, "innerText", {
    get: () => "",
    set: () => {},
    configurable: true,
  });

  class HTMLDocument extends Node {}
  const document = new HTMLDocument();
  Object.assign(document, {
    createElement: (tag) => new HTMLElement(tag),
    createEvent: () => ({}),
    getElementsByTagName: (tag) => (tag === "iframe" ? (environment.sportsbook && environment.sportsbook.iframes) || [] : environment.scripts).map((src) => ({ src })),
    getElementsByClassName: () => [],
    querySelector: () => null,
    querySelectorAll: () => [],
    body: { appendChild() {}, removeChild() {} },
    referrer: environment.referrer ?? "",
  });

  class XMLHttpRequest {
    open() {}
    send() {}
    setRequestHeader(_name, value) {
      header = value;
    }
  }

  const site = environment.sst == null ? "casino" : environment.sportsbook ? "sportsbook" : "members";
  const { install_id, accounts = 1, bsv } = environment.storage[site];
  const storage = {
    cf3: String(install_id === -1 ? 1 : install_id),
    // The current account is not yet stored; the script adds it, reaching the solver's count.
    cf4: Array(Math.max(accounts - 1, 0)).fill("123").join(";"),
    bsv,
  };
  const store = () => {
    if (install_id === -1) throw new Error("storage is full");
  };
  const sandbox = {
    Date: FakeDate,
    Intl: {
      DateTimeFormat: () => ({ resolvedOptions: () => ({ timeZone: environment.timezone }) }),
    },
    URL,
    atob,
    btoa,
    document,
    Node,
    Element,
    HTMLElement,
    HTMLDocument,
    XMLHttpRequest,
    HTMLVideoElement: class {},
    console,
    addEventListener() {},
    setTimeout() {},
    fetch: async (_url, options) => {
      header = options.headers["X-Net-Sync-Term"];
    },
    matchMedia: () => ({ matches: environment.no_pointer ?? false }),
    getComputedStyle: (element) => ({
      get backgroundColor() {
        const name = element.style.cssText.split(" ")[1];
        return colors[name] ?? "rgba(0, 0, 0, 0)";
      },
    }),
    localStorage: { getItem: (key) => storage[key] ?? null, setItem: store },
    location: {
      host: environment.host,
      origin: `https://${environment.host}`,
      hash: environment.hash,
    },
    navigator: {
      userAgent: environment.user_agent,
      hardwareConcurrency: environment.hardware_concurrency,
      vendor: environment.vendor ?? "Google Inc.",
    },
    screen: { width: environment.screen_width, height: environment.screen_height },
  };
  sandbox.window = sandbox;

  if (environment.cookies) {
    const { session_id, user_id } = environment.cookies;
    sandbox.ns_gen5_util = {
      CookieManager: {
        GetSessionId: () => session_id,
        GetCookieAttributeValue: () => user_id,
      },
    };
  }
  if (environment.server_time != null) {
    sandbox.ns_weblib_util = { WebsiteConfig: { SERVER_TIME: environment.server_time } };
  }
  if (environment.connection_id != null) sandbox.readit = { conId: environment.connection_id };
  if (environment.currency_rate != null) {
    sandbox.flashvars = { CURRENCY_EXCHANGE_RATE: environment.currency_rate };
  }
  if (environment.manifest_version != null) {
    sandbox._websiteManifest = { v: environment.manifest_version };
  }
  if (environment.user) {
    const { name, country_id, platform_id, logged_in, site_host } = environment.user;
    sandbox.Locator = {
      config: site_host == null ? undefined : { domain: { host: site_host } },
      user: { username: name, countryId: country_id, platformId: platform_id, isLoggedIn: logged_in },
    };
  }
  if (environment.body != null) {
    const { pathname, search } = new URL(environment.url, `https://${environment.host}`);
    sandbox.ns_gen5_net = { url: pathname + search, body: environment.body };
  }

  vm.createContext(sandbox);
  sandbox.__random = environment.seed;
  vm.runInContext("Math.random = () => __random / 0x7fffffff;", sandbox);
  if (capturePath) return vm.runInContext(fs.readFileSync(capturePath, "utf8"), sandbox);
  if (environment.sst != null) return eventToken(sandbox, environment, (ms) => (clock = ms));
  vm.runInContext(script, sandbox);

  clock = environment.now_ms;
  const xhr = new sandbox.XMLHttpRequest();
  xhr.open("POST", new URL(environment.url, `https://${environment.host}`).href);
  xhr.send();
  return header ?? null;
}

// The members page has a network layer that asks the script for a token through events, and
// objects that the script checks for tampering, which therefore have to look native.
function eventToken(sandbox, environment, setClock) {
  const listeners = {};
  let token = null;
  class ApplicationConfig {}
  const config = Object.assign(new ApplicationConfig(), sandbox.Locator.config);
  const webdriver = environment.webdriver ? { webdriver: true } : {};
  const position = environment.sportsbook?.position;
  const geolocation = position && {
    permissions: { query: () => ({ then: (answer) => answer({ state: "granted" }) }) },
    geolocation: {
      getCurrentPosition: (answer) => {
        const { altitude_accuracy: altitudeAccuracy, timestamp, ...coords } = position;
        answer({ coords: { ...coords, altitudeAccuracy }, timestamp });
      },
    },
  };

  Object.assign(sandbox, {
    addEventListener: (type, listener) => (listeners[type] = listener),
    dispatchEvent: (event) => (token = event.detail),
    CustomEvent: class {
      constructor(type, { detail }) {
        Object.assign(this, { type, detail });
      }
    },
    navigator: Object.create({
      ...sandbox.navigator,
      ...webdriver,
      ...geolocation,
      plugins: [],
      maxTouchPoints: 1,
    }),
    RTCPeerConnection: class {
      constructor() {
        listeners.stun = (candidate) => this.onicecandidate({ candidate });
      }
      createDataChannel() {}
      createOffer() {
        return { then() {} };
      }
      close() {}
    },
    BroadcastChannel: class {
      addEventListener(_type, listener) {
        listeners.otherTab = listener;
      }
      postMessage() {}
    },
    flashvars: { ...sandbox.flashvars, IO: environment.is_exempt ? 1 : environment.clicks_unhooked ? undefined : 0 },
    ns_gen5_config: { ApplicationConfig },
    ns_gen5_ui: { PointerProcessor: class {} },
    boot: { isAppRequest: environment.is_app ? 1 : 0 },
    readit: sandbox.readit,
    ns_datalib_net: { Loader: function Loader() {} },
  });
  sandbox.ns_datalib_net.Loader.prototype.load = function () {};
  const drive = environment.sportsbook && environment.sportsbook.drive;
  const subs = environment.sportsbook && environment.sportsbook.subscriptions;
  if (subs) {
    sandbox.readit = sandbox.Locator.readit = { conId: subs.con_id };
    sandbox.Locator.subscriptionManager = {
      batchSubscribe: subs.subscribe,
      batchUnsubscribe: subs.unsubscribe,
      _streamDataProcessor: { _serverConnection: { _currentTransportMethod: { _tokenConId: subs.con_id } } },
    };
    if (subs.topic_count != null) {
      sandbox.Locator.subscriptionManager.getSubscribedPushTopics = () => new Array(subs.topic_count);
    }
  } else {
    sandbox.Locator.subscriptionManager = undefined;
  }
  sandbox.ns_gen5_ui.PointerProcessor.prototype._clickHandler = () => {};
  sandbox.Locator.config = config;
  sandbox.ns_weblib_util.WebsiteConfig.SST = environment.sst;
  sandbox.ns_gen5_net = { url: "", body: "", Loader: { Counter: 0 } };
  vm.runInContext(
    `console = { debug: Math.max };
     ns_gen5_search = { Serialiser: Function.prototype.toString, Parser: Function.prototype };`,
    sandbox,
  );

  if (environment.is_app) {
    // What the script asks for before it believes to be in the app.
    sandbox.ns_gen5_language = { Resource: {} };
    sandbox.ns_gen5_util.Singleton = { getInstance: () => ({ getValue: () => "a@b.example" }) };
    sandbox.ns_gen5_ui.ModuleContainerAs = { ModuleCache: { acm: {} } };
    sandbox.Locator.subscriptionManager = {
      _streamDataProcessor: { _connectedPublisher: "N" },
    };
  }

  vm.runInContext(script, sandbox, { filename: "bundle.js" });
  const clicks =
    environment.clicked ??
    Array.from({ length: environment.clicks }, (_, click) => [`button${click}`, 0, 0]);
  for (const [className, offsetX, offsetY] of clicks) {
    const click = { isTrusted: true, target: { className }, offsetX, offsetY };
    sandbox.ns_gen5_ui.PointerProcessor.prototype._clickHandler(click);
  }

  for (const data of environment.sportsbook?.other_tabs ?? []) listeners.otherTab({ data });

  const fireLoader = (ms) => {
    setClock(ms);
    sandbox.ns_datalib_net.Loader.prototype.load.call({});
  };
  if (drive) {
    // Explicit request sequence; the last one is the signed request.
    for (const step of drive) {
      setClock(step.clock);
      sandbox.ns_gen5_net.url = step.url;
      sandbox.ns_gen5_net.body = step.body ?? "";
      listeners.xcftr({ detail: 7 });
      // The loader timestamp is set by the installed hook, so fire it after the first request.
      if (step.loader) fireLoader(step.clock);
    }
  } else {
    setClock(environment.now_ms);
    sandbox.ns_gen5_net.url = environment.url;
    sandbox.ns_gen5_net.body = environment.body ?? "";
    const others = environment.sportsbook?.other_tabs?.length ?? 0;
    const requests = (environment.sportsbook?.requests || 1) - others;
    const { stun_answers = [], stun_ended } = environment.sportsbook ?? {};
    for (let request = 0; request < requests; request++) {
      listeners.xcftr({ detail: 7 });
      if (request > 0) continue;

      // The script asks on the first request. Browsers give the addresses in brackets, and end
      // with an empty candidate once all have answered or they give up.
      for (const address of stun_answers) {
        listeners.stun({ candidate: "a", type: "srflx", address });
      }
      if (stun_ended) listeners.stun(null);
    }
  }
  return token;
}

Promise.all(environments.map(token)).then((tokens) => process.stdout.write(JSON.stringify(tokens)));
