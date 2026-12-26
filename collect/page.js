// Paste into the console on a loaded bet365 page to capture the per-session `PageState` inputs
// the solver needs (as opposed to the device `Profile`, which profile.js handles).
// Run it on the page the requests originate from: a members page for the members script, the
// sportsbook for www. Re-read it whenever the session changes (login, new connection), since
// cookies, the user and the sportsbook counters all change during a page's life.
await (async () => {
  const config =
    (window.ns_weblib_util && window.ns_weblib_util.WebsiteConfig) ||
    (window.ns_webconsolelib_util && window.ns_webconsolelib_util.WebsiteConfig) ||
    {};
  const cookies = window.ns_gen5_util && window.ns_gen5_util.CookieManager;
  const locator = window.Locator;
  const user = locator && locator.user;
  const domain = locator && locator.config && locator.config.domain;

  // The sportsbook asks for the position of logged-in visitors. Read it only where the browser
  // already allows that, so that capturing never prompts.
  const readPosition = async () => {
    const permission = await navigator.permissions.query({ name: "geolocation" });
    if (!user || !user.isLoggedIn || permission.state !== "granted") return null;

    const { coords, timestamp } = await new Promise((resolve, reject) =>
      navigator.geolocation.getCurrentPosition(resolve, reject),
    );
    return {
      latitude: coords.latitude,
      longitude: coords.longitude,
      accuracy: coords.accuracy,
      altitude: coords.altitude,
      altitude_accuracy: coords.altitudeAccuracy,
      speed: coords.speed,
      heading: coords.heading,
      timestamp: Math.trunc(timestamp),
    };
  };

  const page = {
    host: location.host,
    hash: location.hash,
    referrer: document.referrer || "",
    scripts: [...document.getElementsByTagName("script")].map((s) => s.src).filter(Boolean),
    server_time: config.SERVER_TIME != null ? Number(config.SERVER_TIME) : null,
    // SST is the server blob the token's filler comes from; required by members/sportsbook.
    sst: config.SST || null,
    // Locator.Guid is sent as X-Request-Id; the solver draws its own if this is null.
    guid: (locator && locator.Guid) || null,
    // Empty until connected, which the token tells apart from missing.
    connection_id: (window.readit && window.readit.conId) ?? null,
    currency_rate:
      (window.flashvars && window.flashvars.CURRENCY_EXCHANGE_RATE != null
        ? String(window.flashvars.CURRENCY_EXCHANGE_RATE)
        : null),
    manifest_version:
      (window._websiteManifest && window._websiteManifest.v) || null,
    cookies: cookies
      ? {
          session_id: cookies.GetSessionId() || "",
          user_id: cookies.GetCookieAttributeValue("usdi", "uqid") || "",
        }
      : null,
    user: user
      ? {
          name: user.username || null,
          country_id: user.countryId != null ? String(user.countryId) : null,
          platform_id:
            user.platformId != null
              ? String(user.platformId)
              : config.PLATFORM_ID != null
                ? String(config.PLATFORM_ID)
                : null,
          logged_in: !!user.isLoggedIn,
          site_host: (domain && domain.host) || null,
        }
      : null,
    // Clicks and the sportsbook session counters are not directly readable from the page;
    // a monitor tracks them from what it observes. Start fresh and advance as the page is used.
    clicks: 0,
    is_exempt: window.flashvars?.IO == 1,
    clicks_unhooked: window.flashvars?.IO !== 0,
    is_app: window.boot?.isAppRequest == 1,
    sportsbook: {
      requests: 1,
      iframes: [...document.getElementsByTagName("iframe")].map((f) => f.src).filter(Boolean),
      bet_build_ms: 0,
      first_bet_ms: 0,
      last_request_ms: null,
      subscribe: null,
      unsubscribe: null,
      subscribed_topics: null,
      position: await readPosition().catch(() => null),
    },
  };
  return JSON.stringify(page);
})();
