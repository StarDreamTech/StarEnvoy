// The toolbar gesture grants activeTab only for the page the user picked.
chrome.action.onClicked.addListener((tab) => {
  chrome.sidePanel.open({ windowId: tab.windowId }).catch(() => {
    console.warn('无法打开星使侧栏，请重试。');
  });
});
