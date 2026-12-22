// The "legacy" build runs on older phones too; its types are the same as the main one's.
declare module 'pdfjs-dist/legacy/build/pdf.min.mjs' {
  export * from 'pdfjs-dist';
}
