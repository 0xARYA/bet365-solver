// The interpreter's registers. A call works on the caller's registers and puts them back on
// return, except for those the called function shares.
const r = [];
let receiver = window;
let depth = 0;
let shared = new Set();

// The interpreter discards an error raised outside a `try` and carries on with the next
// instruction, reading whatever the registers still hold.
let inTry = false;
let unwound = false;

function discard(error) {
  if (inTry) throw error;
}

function enterTry() {
  const outer = inTry;
  inTry = true;
  return outer;
}

function enterCatch() {
  inTry = false;
  unwound = false;
}

function leaveTry(outer) {
  inTry = outer;
}

// `into` is the register the result goes to. The interpreter writes it before the shared
// ones, so it is lost when it is one of them.
function called(into, callee, parameters, ...passed) {
  const before = r.slice();
  depth++;
  parameters.forEach((register, position) => (r[register] = passed[position]));

  try {
    const result = callee();
    before[into] = result;
    for (const register of shared) before[register] = r[register];
    restore(before);
    return before[into];
  } catch (error) {
    // Only the innermost call is undone, and what it shared is lost.
    if (!unwound) restore(before);
    unwound = true;
    throw error;
  } finally {
    depth--;
    if (depth === 0) shared = new Set();
  }
}

function share(...registers) {
  for (const register of registers) shared.add(register);
}

function restore(before) {
  for (let register = 0; register < 256; register++) r[register] = before[register];
}

// Functions the page calls start outside any `try`, whatever the program is doing.
function detached(callee, parameters) {
  return function (...passed) {
    const outer = inTry;
    inTry = false;
    receiver = this;
    try {
      return called("returned", callee, parameters, ...passed);
    } finally {
      inTry = outer;
    }
  };
}

