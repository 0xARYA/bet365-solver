// Paste into the console on the site, in the browser you want to present. It evaluates to
// the JSON that `Profile` reads. The drawing steps mirror the site's script exactly.
(() => {
  const names =
    "ActiveBorder|ActiveCaption|ActiveText|AppWorkspace|Background|ButtonBorder|ButtonFace|ButtonHighlight|ButtonShadow|ButtonText|Canvas|CanvasText|CaptionText|Field|FieldText|GrayText|Highlight|HighlightText|InactiveBorder|InactiveCaption|InactiveCaptionText|InfoBackground|InfoText|LinkText|Mark|MarkText|Menu|MenuText|Scrollbar|ThreeDDarkShadow|ThreeDFace|ThreeDHighlight|ThreeDLightShadow|ThreeDShadow|VisitedText|Window|WindowFrame|WindowText".split(
      "|",
    );

  const probe = document.createElement("div");
  probe.style.display = "none";
  document.body.appendChild(probe);
  const style = getComputedStyle(probe);
  const colors = {};
  for (const name of names) {
    probe.style.cssText = `background-color: ${name} !important`;
    colors[name] = style.backgroundColor;
  }
  document.body.removeChild(probe);

  const draw = (text) => {
    const canvas = document.createElement("canvas");
    canvas.width = 280;
    canvas.height = 60;
    const context = canvas.getContext("2d");
    context.fillStyle = "rgb(0,128,0)";
    context.fillRect(0, 0, 280, 60);
    context.fillStyle = "rgb(255,165,0)";
    context.font = "16pt Arial";
    context.fillText(text, 10, 40);
    context.strokeStyle = "rgb(0,128,128)";
    context.beginPath();
    context.arc(200, 30, 20, 0, 6);
    context.stroke();
    return canvas;
  };
  const first = draw("b3-FP-v1-alpha");
  const firstImage = first.toDataURL();
  const unstable = firstImage !== first.toDataURL();
  const secondImage = draw("x9-FP-v1-bravo").toDataURL();

  // Checks of the script that a genuine browser can fail because of how it is built or set up.
  // Those for automation and tampering are left out, which keeps their bits at zero.
  const agent = navigator.userAgent;
  let detections = 0;
  let tampering = 0;

  const isDesktopChrome = /Chrome/.test(agent) && !/Android|Windows NT 6\.2/.test(agent);
  if (isDesktopChrome && window.MediaSource && MediaSource.isTypeSupported) {
    const plays = (codecs) => MediaSource.isTypeSupported(`video/mp4; codecs="${codecs}"`);
    if (!plays("avc1.42E01E, mp4a.40.2") || plays("avc1.42E01E, mp4a.402")) tampering |= 1 << 14;
    if (navigator.mediaCapabilities && !plays("avc1.42E01E")) tampering |= 1 << 13;
  }

  const plugins = [...(navigator.plugins || [])].map((plugin) => plugin.name);
  const hasViewer = plugins.some((name) => /^(Chrome|Microsoft Edge) PDF Viewer$/.test(name));
  const hasFewPlugins = plugins.length === 2 || plugins.length === 3;
  if (window.chrome && hasFewPlugins && !hasViewer && !/Android|OPR|QtWebEngine/.test(agent)) {
    tampering |= 1 << 9;
  }

  const memory = navigator.deviceMemory;
  if (memory !== undefined && !(Number.isInteger(memory) && memory >= 1 && memory <= 128)) {
    detections |= 1 << 19;
  }

  const sample = document.createElement("div");
  sample.innerText = "bet365-Sportsbook";
  sample.style.cssText = "font-family: Wingdings; display: inline; font-size: 12px";
  document.body.appendChild(sample);
  const width = parseInt(sample.getBoundingClientRect().width);
  document.body.removeChild(sample);
  const hasWingdings = width === 171;
  const mayHaveWingdings = /windows|macintosh|cros/i.test(agent);
  if ((hasWingdings && !mayHaveWingdings) || (width < 100 && /windows/i.test(agent))) {
    tampering |= 1 << 26;
    detections |= 1 << 8;
  }

  // Each part of the site has a storage of its own, and this reads that of the open page. Run it
  // on the others too and put their entries together, or leave them out for a first visit.
  const site = /^(members|casino)\./.exec(location.host)?.[1] ?? "sportsbook";
  const accounts = localStorage.getItem("cf4");
  const stored = {
    install_id: Number(localStorage.getItem("cf3")) || null,
    accounts: accounts ? accounts.split(";").length : 0,
    bsv: localStorage.getItem("bsv"),
  };

  return JSON.stringify({
    user_agent: navigator.userAgent,
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    timezone_offset: new Date().getTimezoneOffset(),
    screen_width: screen.width,
    screen_height: screen.height,
    hardware_concurrency: navigator.hardwareConcurrency,
    system_colors: colors,
    canvas_images: [firstImage, secondImage],
    canvas_unstable: unstable,
    no_pointer: matchMedia("(pointer: none)").matches,
    storage: { [site]: stored },
    stack_marker: (navigator.vendor || "").startsWith("Apple") ? "I" : "K",
    detection_flags: detections,
    tamper_flags: tampering,
  });
})();
