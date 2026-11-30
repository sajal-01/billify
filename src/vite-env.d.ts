/// <reference types="vite/client" />

declare module "pdfmake/build/pdfmake" {
  import type * as pdfMake from "pdfmake";
  const instance: typeof pdfMake;
  export default instance;
}
