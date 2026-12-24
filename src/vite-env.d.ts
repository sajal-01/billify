/// <reference types="vite/client" />

declare const __APP_ENV__: "development" | "production" | "release";
declare const __BILLIFY_DEV__: boolean;

declare module "pdfmake/build/pdfmake" {
  import type * as pdfMake from "pdfmake";
  const instance: typeof pdfMake;
  export default instance;
}
