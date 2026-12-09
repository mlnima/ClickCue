/* global chrome */
chrome.tabs.onUpdated.addListener((tabId, change) => {
  const marker = "data:text/html,ClickCue%20task%20tab#";
  if (!change.url?.startsWith(marker)) return;
  const nonce = change.url.slice(marker.length);
  if (!/^[a-f0-9]{32}$/.test(nonce)) return;
  chrome.tabs
    .group({ tabIds: [tabId] })
    .then((groupId) => {
      return chrome.tabGroups.update(groupId, { title: "ClickCue", color: "cyan" });
    })
    .catch(() => {});
});
