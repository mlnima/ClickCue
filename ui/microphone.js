import { button, icon, note, rpc } from "./dom.js";

let active;
export const cancelMic = () => {
  if (active) {
    active.cancelled = true;
    if (active.recorder.state !== "inactive") active.recorder.stop();
    active.stream.getTracks().forEach((t) => t.stop());
  }
};
const pcm = async (blob) => {
  const decoder = new AudioContext();
  let src;
  try {
    src = await decoder.decodeAudioData(await blob.arrayBuffer());
  } finally {
    await decoder.close();
  }
  const offline = new OfflineAudioContext(
    1,
    Math.min(960000, Math.ceil(src.duration * 16000)),
    16000,
  );
  const input = offline.createBufferSource();
  input.buffer = src;
  input.connect(offline.destination);
  input.start();
  const audio = (await offline.startRendering()).getChannelData(0);
  const bytes = new Uint8Array(audio.length * 2);
  const view = new DataView(bytes.buffer);
  for (let i = 0; i < audio.length; i++) {
    view.setInt16(i * 2, Math.round(Math.max(-1, Math.min(1, audio[i])) * 32767), true);
  }
  let binary = "";
  for (let i = 0; i < bytes.length; i += 8192) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
  }
  return btoa(binary);
};
export const microphone = (prompt) => {
  const showRecording = (recording) => {
    const label = recording ? "Finish dictation" : "Dictate";
    control.title = label;
    control.setAttribute("aria-label", label);
    control.setAttribute("aria-pressed", String(recording));
    control.classList.toggle("stop", recording);
    control.replaceChildren(icon(recording ? "stop" : "mic"));
  };
  const control = button(
    "",
    async () => {
      if (active) {
        if (active.recorder.state !== "inactive") active.recorder.stop();
        return;
      }
      control.disabled = true;
      let stream;
      try {
        stream = await navigator.mediaDevices.getUserMedia({ audio: true });
        if (!control.isConnected) {
          stream.getTracks().forEach((t) => t.stop());
          return;
        }
        const recorder = new MediaRecorder(stream);
        const capture = { stream, recorder, cancelled: false };
        const chunks = [];
        recorder.ondataavailable = (event) => chunks.push(event.data);
        recorder.onstop = async () => {
          clearTimeout(timer);
          stream.getTracks().forEach((t) => t.stop());
          active = undefined;
          showRecording(false);
          if (capture.cancelled) return;
          try {
            control.disabled = true;
            const recording = await pcm(new Blob(chunks, { type: recorder.mimeType }));
            const words = await rpc("dictate", { pcm: recording });
            prompt.value = [prompt.value, words].filter(Boolean).join(" ");
            prompt.dispatchEvent(new Event("input"));
          } catch (e) {
            note(e);
          } finally {
            control.disabled = false;
          }
        };
        recorder.start();
        const timer = setTimeout(() => {
          if (recorder.state === "recording") recorder.stop();
        }, 60000);
        active = capture;
        showRecording(true);
      } catch (e) {
        stream?.getTracks().forEach((t) => t.stop());
        throw e;
      } finally {
        control.disabled = false;
      }
    },
    "quiet dictation",
  );
  showRecording(false);
  return control;
};
