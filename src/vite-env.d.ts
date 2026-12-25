/// <reference types="vite/client" />

declare const __APP_ENV__: "development" | "production" | "release";
declare const __BILLIFY_DEV__: boolean;

declare module "*.ttf?gzip-pdf-font" {
  export const url: string;
  export const gzip: boolean;
}

declare module "pdfmake/src/base.js" {
  import type {
    TDocumentDefinitions,
    TFontDictionary,
  } from "pdfmake/interfaces";
  import type OutputDocument from "pdfmake/src/OutputDocument.js";

  export default class PdfMakeBase {
    readonly sharedVirtualfs: {
      writeFileSync(name: string, bytes: Uint8Array): void;
    };
    protected localAccessPolicy: ((path: string) => boolean) | undefined;
    setUrlAccessPolicy(policy: (url: string) => boolean): void;
    addFonts(fonts: TFontDictionary): void;
    createPdf(document: TDocumentDefinitions): OutputDocument;
    protected _transformToDocument(pdf: Promise<unknown>): unknown;
  }
}

declare module "pdfmake/src/OutputDocument.js" {
  export default class OutputDocument {
    constructor(pdf: Promise<unknown>);
    getBuffer(): Promise<Uint8Array>;
  }
}
