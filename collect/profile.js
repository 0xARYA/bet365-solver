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
    install_id: Number(localStorage.getItem("cf3") || Math.floor(Math.random() * 0x7fffffff)),
    known_accounts: localStorage.getItem("cf4"),
    bsv: localStorage.getItem("bsv"),
  });
})();
