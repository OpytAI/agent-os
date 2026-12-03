-- @generated from contracts/browser.kdl by //contracts/codegen:projector — do not edit.
--!strict

export type BrowserViewport = {
  width: number,
  height: number,
}

export type BrowserCreateOptions = {
  headless: boolean,
  timeout_seconds: number,
  viewport: BrowserViewport?,
}

export type BrowserMetadata = {
  headless: boolean,
  viewport: BrowserViewport,
  active_page_id: string,
}

export type BrowserPage = {
  id: string,
  url: string,
  title: string,
}

export type BrowserPages = {
  items: { BrowserPage },
}

export type BrowserPageTarget = {
  page_id: string?,
}

export type BrowserGotoRequest = {
  page_id: string?,
  url: string,
  wait_until: number,
}

export type BrowserLocatorRequest = {
  page_id: string?,
  selector: string,
}

export type BrowserFillRequest = {
  page_id: string?,
  selector: string,
  value: string,
}

export type BrowserPointRequest = {
  page_id: string?,
  x: number,
  y: number,
}

export type BrowserTypeRequest = {
  page_id: string?,
  text: string,
  delay_ms: number,
}

export type BrowserKeyRequest = {
  page_id: string?,
  key: string,
}

export type BrowserScrollRequest = {
  page_id: string?,
  delta_x: number,
  delta_y: number,
}

export type BrowserScreenshotRequest = {
  page_id: string?,
  full_page: boolean,
}

export type BrowserString = {
  value: string,
}

export type BrowserBytes = {
  value: string,
}

export type Operations = {
  ["pages.list"]: () -> BrowserPages,
  ["pages.goto"]: (BrowserGotoRequest) -> BrowserPage,
  ["pages.title"]: (BrowserPageTarget) -> BrowserString,
  ["pages.text"]: (BrowserLocatorRequest) -> BrowserString,
  ["pages.click"]: (BrowserLocatorRequest) -> (),
  ["pages.fill"]: (BrowserFillRequest) -> (),
  ["computer.screenshot"]: (BrowserScreenshotRequest) -> BrowserBytes,
  ["computer.click"]: (BrowserPointRequest) -> (),
  ["computer.type"]: (BrowserTypeRequest) -> (),
  ["computer.key"]: (BrowserKeyRequest) -> (),
  ["computer.scroll"]: (BrowserScrollRequest) -> (),
}

return {}
