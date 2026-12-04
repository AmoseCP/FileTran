"use strict";

const translations = {
  zh: {
    subtitle: "局域网文件互传",
    title: "电脑与手机互传",
    description: "在同一 Wi-Fi 下，发送和接收文本与文件。",
    connecting: "正在连接…",
    connected: "已连接 · 手机 {phone}",
    waiting: "等待扫码",
    offline: "连接中断",
    scan: "请用手机相机扫描电脑上 FileTran 的二维码。",
    reconnect: "正在重连。请确认电脑上的 FileTran 仍在运行，并连接同一 Wi-Fi。",
    expired: "二维码已失效，请在电脑上刷新后重新扫码。",
    disconnected: "连接已结束，请在电脑上刷新二维码并重新扫描。",
    sendTitle: "发送到电脑",
    textLabel: "要发送的文本",
    placeholder: "输入或粘贴文字…",
    choose: "选择文件…",
    send: "发送文本",
    history: "传输记录",
    empty: "收发的文本和文件会显示在这里。",
    computer: "电脑",
    phone: "手机",
    download: "下载",
    copy: "复制文本",
    copied: "已复制",
    manualCopy: "文本已选中，请在手机上长按复制。",
    sent: "已发送",
    uploading: "正在发送 {name}…",
    filesSent: "已发送 {count} 个文件",
    fileError: "{name}：{error}",
    tooLarge: "文本最多 32 KB，单个文件最多 512 MB。",
    invalid: "请输入文字或选择名称有效的文件。",
    busy: "当前同时传输的文件较多，请稍后重试。",
    full: "传输空间已满，可在电脑上断开不用的设备。",
    missing: "找不到此文件。",
    io: "传输失败，请重试。",
  },
  en: {
    subtitle: "Local file transfer",
    title: "Phone and computer transfer",
    description: "Send and receive text and files on the same Wi-Fi.",
    connecting: "Connecting…",
    connected: "Connected · Phone {phone}",
    waiting: "Waiting for a scan",
    offline: "Connection lost",
    scan: "Use your phone camera to scan the QR code in FileTran on your computer.",
    reconnect: "Reconnecting. Keep FileTran open and check that both devices are on the same Wi-Fi.",
    expired: "This QR code has expired. Refresh it on your computer and scan the new one.",
    disconnected: "This connection ended. Refresh the QR code on your computer and scan it again.",
    sendTitle: "Send to computer",
    textLabel: "Text to send",
    placeholder: "Type or paste text…",
    choose: "Choose files…",
    send: "Send text",
    history: "Transfers",
    empty: "Your text and files will appear here.",
    computer: "Computer",
    phone: "Phone",
    download: "Download",
    copy: "Copy text",
    copied: "Copied",
    manualCopy: "Text selected. Touch and hold to copy it.",
    sent: "Sent",
    uploading: "Sending {name}…",
    filesSent: "Sent {count} file(s)",
    fileError: "{name}: {error}",
    tooLarge: "Text is limited to 32 KB and files to 512 MB each.",
    invalid: "Enter some text or choose a file with a valid name.",
    busy: "Several files are transferring. Try again in a moment.",
    full: "Transfer storage is full. Disconnect unused devices on the computer.",
    missing: "This file could not be found.",
    io: "Transfer failed. Try again.",
  },
};

const find = (id) => document.getElementById(id);
const languageInput = find("language");
const textInput = find("text");
const fileInput = find("files");
const textButton = find("send");
const fileButton = find("choose");
const progress = find("progress");
const noticeNode = find("notice");
const connection = find("connection");
const messages = find("messages");
const postHeaders = { "X-FileTran": "1" };

let language = "zh";
try {
  if (localStorage.getItem("filetran-language") === "en") language = "en";
} catch {
  // Storage can be unavailable in private browsers.
}
let notice;
let connectionLabel = "connecting";
let phoneNumber;
let cursor = 0;
let ended = false;
let pairingPending = Boolean(location.hash);

function translate(key, values = {}) {
  return (translations[language][key] ?? translations[language].io)
    .replace(/\{(\w+)\}/g, (_, field) => values[field] ?? "");
}

function updateLanguage() {
  document.documentElement.lang = language === "zh" ? "zh-CN" : "en";
  document.title = "FileTran · " + translate("subtitle");
  languageInput.value = language;
  for (const node of document.querySelectorAll("[data-i18n]")) {
    node.textContent = translate(node.dataset.i18n, { phone: phoneNumber });
  }
  for (const node of document.querySelectorAll("[data-placeholder]")) {
    node.placeholder = translate(node.dataset.placeholder);
  }
  updateNotice();
}

function setConnection(state, label, description = "description") {
  connection.dataset.state = state;
  connectionLabel = label;
  const tag = find("connection-text");
  tag.dataset.i18n = label;
  tag.textContent = translate(label, { phone: phoneNumber });
  const info = find("intro-description");
  info.dataset.i18n = description;
  info.textContent = translate(description);
}

function setNotice(key, isError = false, values = {}) {
  notice = { key, isError, values };
  updateNotice();
}

function updateNotice() {
  noticeNode.hidden = !notice;
  if (!notice) return;
  const values = { ...notice.values };
  if (values.error) values.error = translate(values.error);
  noticeNode.textContent = translate(notice.key, values);
  noticeNode.dataset.error = String(notice.isError);
}

async function request(url, body) {
  const options = body === undefined ? {} : {
    method: "POST",
    headers: { ...postHeaders, "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
  const response = await fetch(url, options);
  if (!response.ok) {
    const error = await response.json().catch(() => ({}));
    throw new Error(error.error ?? "io");
  }
  return response;
}

function upload(file) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open("POST", "/api/file?name=" + encodeURIComponent(file.name));
    xhr.setRequestHeader("X-FileTran", "1");
    xhr.upload.addEventListener("progress", (event) => {
      if (event.lengthComputable) progress.value = 100 * event.loaded / event.total;
    });
    xhr.addEventListener("load", () => {
      if (xhr.status === 204) {
        resolve();
        return;
      }
      let error = "io";
      try { error = JSON.parse(xhr.responseText).error ?? error; } catch {}
      reject(new Error(error));
    });
    xhr.addEventListener("error", () => reject(new Error("io")));
    xhr.send(file);
  });
}

function clearConnection(description) {
  ended = true;
  setConnection("offline", "offline", description);
  find("transfer").hidden = true;
  find("history").hidden = true;
  messages.replaceChildren();
}

async function poll() {
  if (ended || pairingPending) return;
  try {
    const data = await (await request("/api/messages?after=" + cursor)).json();
    phoneNumber = data.phone;
    setConnection("connected", "connected");
    find("transfer").hidden = false;
    find("history").hidden = false;
    for (const message of data.messages) {
      renderMessage(message);
      cursor = message.id;
    }
    find("empty").hidden = cursor !== 0;
  } catch (error) {
    if (error.message === "disconnected") {
      if (phoneNumber) clearConnection("disconnected");
      else {
        ended = true;
        setConnection("waiting", "waiting", "scan");
      }
      return;
    }
    setConnection("offline", "offline", "reconnect");
  }
  window.setTimeout(poll, connectionLabel === "connected" ? 900 : 1800);
}

function element(tag, cssClass, text) {
  const node = document.createElement(tag);
  if (cssClass) node.className = cssClass;
  if (text !== undefined) node.textContent = text;
  return node;
}

function translatedNode(tag, cssClass, key) {
  const node = element(tag, cssClass, translate(key));
  node.dataset.i18n = key;
  return node;
}

function renderMessage(message) {
  const row = element("li");
  row.dataset.sender = message.sender;
  row.append(translatedNode("span", "sender", message.sender));
  const body = element("div", "bubble");
  if (message.kind === "text") {
    const text = element("p", "message-text", message.text);
    const copy = translatedNode("button", "copy", "copy");
    copy.type = "button";
    copy.addEventListener("click", () => copyText(text));
    body.append(text, copy);
  } else {
    const file = element("div", "attachment");
    const info = element("div");
    const size = message.size < 1024 ? message.size + " B"
      : message.size < 1048576 ? (message.size / 1024).toFixed(1) + " KB"
      : (message.size / 1048576).toFixed(1) + " MB";
    info.append(element("strong", "", message.name), element("span", "size", size));
    const link = translatedNode("a", "download", "download");
    link.href = "/api/files/" + message.id;
    link.download = message.name;
    file.append(info, link);
    body.append(file);
  }
  row.append(body);
  messages.append(row);
}

async function copyText(node) {
  if (navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(node.textContent);
      setNotice("copied");
      return;
    } catch {}
  }
  const selection = window.getSelection();
  const range = document.createRange();
  range.selectNodeContents(node);
  selection.removeAllRanges();
  selection.addRange(range);
  try {
    if (document.execCommand("copy")) {
      selection.removeAllRanges();
      setNotice("copied");
      return;
    }
  } catch {}
  setNotice("manualCopy");
}

languageInput.addEventListener("change", () => {
  language = languageInput.value;
  try { localStorage.setItem("filetran-language", language); } catch {}
  updateLanguage();
});

find("text-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  if (!textInput.value.trim()) return;
  textButton.disabled = true;
  const text = textInput.value;
  try {
    await request("/api/text", { text });
    if (textInput.value === text) textInput.value = "";
    setNotice("sent");
  } catch (error) {
    setNotice(error.message, true);
  } finally {
    textButton.disabled = false;
  }
});

fileButton.addEventListener("click", () => fileInput.click());
fileInput.addEventListener("change", async () => {
  const files = Array.from(fileInput.files);
  if (!files.length) return;
  fileInput.value = "";
  fileButton.disabled = true;
  let count = 0;
  const failures = [];
  for (const file of files) {
    progress.hidden = false;
    progress.value = 0;
    setNotice("uploading", false, { name: file.name });
    try {
      if (file.size > 512 * 1024 * 1024) throw new Error("tooLarge");
      await upload(file);
      count += 1;
    } catch (error) {
      failures.push({ name: file.name, error: error.message });
    }
  }
  if (failures.length) setNotice("fileError", true, failures[0]);
  else setNotice("filesSent", false, { count });
  progress.hidden = true;
  fileButton.disabled = false;
});

async function connect() {
  updateLanguage();
  if (pairingPending) {
    const token = location.hash.slice(1);
    try {
      await request("/api/pair", { token });
    } catch (error) {
      setConnection("offline", "offline", error.message);
      return;
    } finally {
      history.replaceState(null, "", location.pathname);
      pairingPending = false;
    }
  }
  void poll();
}

void connect();
