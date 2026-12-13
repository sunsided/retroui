// Runs a module without a window. The first message is the module, all others are encoded calls.
// Answers each call with the encoded outcome, or with null after a crash.
let handle;

const start = (code) => {
  // A worker can only compute, so requests get no answer.
  const imports = { retroui: { request: () => 0, answer: () => {} } };
  const { exports } = new WebAssembly.Instance(new WebAssembly.Module(code), imports);

  return (call) => {
    const address = exports.retroui_buffer(call.length) >>> 0;
    new Uint8Array(exports.memory.buffer).set(call, address);

    const place = BigInt.asUintN(64, exports.retroui_handle());
    const [from, length] = [place >> 32n, place & 0xffffffffn].map(Number);
    // The memory may have grown, so this has to be a new view.
    return new Uint8Array(exports.memory.buffer, from, length).slice();
  };
};

onmessage = ({ data }) => {
  try {
    if (handle) {
      postMessage(handle(data));
    } else {
      handle = start(data);
    }
  } catch (error) {
    console.warn("A worker has crashed:", error);
    postMessage(null);
    close();
  }
};
