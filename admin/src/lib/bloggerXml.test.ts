// @vitest-environment jsdom
/**
 * Unit tests for the client-side Blogger XML import/export
 * (docs/v3/09-blogger-compatibility.md). Needs jsdom: parsing uses
 * the browser's DOMParser. These mirror the Rust integration tests
 * in `crates/wordless-blogger/tests/import_export.rs` — the two
 * sides must agree on counts and on the round-trip.
 */
import { describe, expect, it } from "vitest";
import { exportBloggerXml, lookupGadget, parseBloggerXml, parseSkinVariables } from "./bloggerXml";

const MINIMAL = `<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE html>
<html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2" b:responsive="true"
      xmlns:b="http://www.google.com/2005/gml/b" xmlns:data="http://www.google.com/2005/gml/data"
      xmlns:expr="http://www.google.com/2005/gml/expr">
<head>
<title>Minimal Blog</title>
<b:skin><![CDATA[
<Variable name="linkColor" description="Link color" type="color" default="#0F766E" value="#0F766E"/>
body { color: #333; }
]]></b:skin>
</head>
<body>
<b:section class="main" id="main" name="Main" showaddelement="yes">
  <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts">
    <b:widget-settings>
      <b:widget-setting name="postsPerPage">5</b:widget-setting>
    </b:widget-settings>
    <b:includable id="main">
      <b:loop values="data:posts" var="post">
        <data:post.title/>
      </b:loop>
    </b:includable>
  </b:widget>
</b:section>
<b:section class="sidebar" id="sidebar" name="Sidebar" showaddelement="yes">
  <b:widget id="BlogSearch1" type="BlogSearch" locked="false" title="Search" />
  <b:widget id="Label1" type="Label" locked="false" title="Labels">
    <b:widget-settings>
      <b:widget-setting name="display">cloud</b:widget-setting>
      <b:widget-setting name="showFreqNumbers">true</b:widget-setting>
    </b:widget-settings>
  </b:widget>
  <b:widget id="Translate1" type="Translate" locked="false" title="Translate" />
</b:section>
</body>
</html>`;

describe("parseBloggerXml", () => {
  it("parses sections, widgets and skin variables, and maps gadgets", () => {
    const result = parseBloggerXml(MINIMAL);
    expect("error" in result).toBe(false);
    if ("error" in result) return;
    expect(result.report.name).toBe("Minimal Blog");
    expect(result.report.widgetsTotal).toBe(4);
    expect(result.report.supported).toBe(3);
    expect(result.report.passthrough).toBe(1);
    expect(result.report.variables).toHaveLength(1);
    expect(result.report.variables[0]!.name).toBe("linkColor");
    expect(result.report.expressionsNotConverted).toBeGreaterThan(0);
    const blog = result.doc.sections.find((s) => s.id === "main")!.widgets[0]!;
    expect(blog.kind).toBe("blog-posts");
    expect(blog.settings.postsPerPage).toBe(5);
    const label = result.doc.sections.find((s) => s.id === "sidebar")!.widgets[1]!;
    expect(label.kind).toBe("labels");
    expect(label.settings.display).toBe("cloud");
    expect(label.settings.showCounts).toBe(true);
    const translate = result.doc.sections.find((s) => s.id === "sidebar")!.widgets[2]!;
    expect(translate.kind).toBe("blogger-raw");
    expect(translate.bloggerRaw).toContain("Translate1");
  });

  it("fails with a reason for plain HTML and for broken XML", () => {
    const plain = parseBloggerXml("<html><body><p>hi</p></body></html>");
    expect("error" in plain).toBe(true);
    if (!("error" in plain)) return;
    expect(plain.error).toContain("Not a Blogger template");
    const broken = parseBloggerXml("not xml at all");
    expect("error" in broken).toBe(true);
  });

  it("adds a blog widget when the template has none, and says so", () => {
    const noBlog = MINIMAL.replace(/<b:widget id="Blog1"[\s\S]*?<\/b:widget>/, "");
    const result = parseBloggerXml(noBlog);
    expect("error" in result).toBe(false);
    if ("error" in result) return;
    expect(
      result.doc.sections.flatMap((s) => s.widgets).some((w) => w.kind === "blog-posts"),
    ).toBe(true);
    expect(result.report.warnings.some((w) => w.includes("no Blog widget"))).toBe(true);
  });
});

describe("parseSkinVariables", () => {
  it("reads Variable definitions and falls back to the default", () => {
    const vars = parseSkinVariables(
      `<Variable name="a" description="A" type="color" default="#fff" value="#000"/>\n<Variable name="b" type="font" default="Georgia"/>`,
    );
    expect(vars).toHaveLength(2);
    expect(vars[0]!.value).toBe("#000");
    expect(vars[1]!.value).toBe("Georgia");
  });
});

describe("lookupGadget", () => {
  it("covers the common gadgets and returns undefined for unknown ones", () => {
    expect(lookupGadget("Label")?.kind).toBe("labels");
    expect(lookupGadget("AdSense")?.status).toBe("placeholder");
    expect(lookupGadget("Translate")?.status).toBe("passthrough");
    expect(lookupGadget("SomeFutureGadget")).toBeUndefined();
  });
});

describe("parseBloggerXml Azuranook-shaped file", () => {
  // The real Azuranook template (Dec 2026): its `<head>` tags are
  // escaped as text, `<b:skin>` sits as a direct child of `<html>`,
  // the literal `<title>` is "Page not found", and the blog title
  // lives in `og:title`. Header and LinkList data are written in
  // the file. Mirrors the Rust tests in
  // `crates/wordless-blogger/tests/azuranook.rs`.
  const AZURANOOK_SHAPED = `<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE html>
<html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2" b:responsive="true"
      xmlns:b="http://www.google.com/2005/gml/b" xmlns:data="http://www.google.com/2005/gml/data"
      xmlns:expr="http://www.google.com/2005/gml/expr">
&lt;head&gt;
<meta content="Azura Nook" property="og:title"/>
<title>Page not found</title>
&lt;/head&gt;
<b:skin><![CDATA[
body { background: #f1f1f1; }
]]></b:skin>
<b:template-skin><![CDATA[
@media (max-width: 768px) { body { font-size: 13px; } }
]]></b:template-skin>
<body>
<b:section class="main" id="main" name="Main" showaddelement="yes">
  <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts">
    <b:widget-settings>
      <b:widget-setting name="timestampLabel">MMM d, yyyy</b:widget-setting>
    </b:widget-settings>
  </b:widget>
  <b:widget id="Header1" type="Header" locked="false" title="Azura Nook">
    <b:widget-settings>
      <b:widget-setting name="displayUrl">https://example.com/logo.png</b:widget-setting>
      <b:widget-setting name="displayWidth">550</b:widget-setting>
      <b:widget-setting name="displayHeight">98</b:widget-setting>
    </b:widget-settings>
  </b:widget>
  <b:widget id="LinkList1" type="LinkList" locked="false" title="Services">
    <b:widget-settings>
      <b:widget-setting name="link-1">https://example.com/about</b:widget-setting>
      <b:widget-setting name="text-1">About</b:widget-setting>
      <b:widget-setting name="link-0">https://example.com/</b:widget-setting>
      <b:widget-setting name="text-0">Home</b:widget-setting>
    </b:widget-settings>
  </b:widget>
  <b:widget id="Image1" type="Image" locked="false" title="Eyes in the Sky">
    <b:widget-settings>
      <b:widget-setting name="displayUrl">https://example.com/sky.png</b:widget-setting>
      <b:widget-setting name="link">https://example.com/</b:widget-setting>
    </b:widget-settings>
  </b:widget>
</b:section>
</body>
</html>`;

  it("finds the skin outside the escaped head and the title in og:title", () => {
    const result = parseBloggerXml(AZURANOOK_SHAPED);
    expect("error" in result).toBe(false);
    if ("error" in result) return;
    expect(result.report.name).toBe("Azura Nook");
    expect(result.report.widgetsTotal).toBe(4);
    expect(
      result.report.warnings.some((w) => w.includes("b:template-skin")),
    ).toBe(true);
    const blog = result.doc.sections[0]!.widgets.find((w) => w.id === "Blog1")!;
    expect(blog.settings.dateFormat).toBe("MMM d, yyyy");
    const header = result.doc.sections[0]!.widgets.find((w) => w.id === "Header1")!;
    expect(header.settings.imageUrl).toBe("https://example.com/logo.png");
    expect(header.settings.logoWidth).toBe(550);
    expect(header.settings.logoHeight).toBe(98);
    const links = result.doc.sections[0]!.widgets.find((w) => w.id === "LinkList1")!;
    expect(links.settings.links).toBe(
      "Home, https://example.com/\nAbout, https://example.com/about",
    );
    const image = result.doc.sections[0]!.widgets.find((w) => w.id === "Image1")!;
    expect(image.settings.imageUrl).toBe("https://example.com/sky.png");
    expect(image.settings.linkUrl).toBe("https://example.com/");
  });

  it("self-hosts the Azuranook logo and warns about other remote images", () => {
    // The fixture above uses example.com images, so those stay
    // remote and are reported; the real logo URL is rewritten.
    const shaped = parseBloggerXml(AZURANOOK_SHAPED);
    expect("error" in shaped).toBe(false);
    if ("error" in shaped) return;
    expect(
      shaped.report.warnings.filter((w) => w.includes("cannot download it")),
    ).toHaveLength(2);
    const logoXml = AZURANOOK_SHAPED.replaceAll(
      "https://example.com/logo.png",
      "https://blogger.googleusercontent.com/img/a/AVvXsEgaIyjvVs1pxsDIR7Eo0f__pypBFrBND8a1WJBGJ0G5sL0p6HKLOoqymvw70_TueNIsA5oqUtW37sf-Y-JxFTV1o9NzoZcSUOzBjY7HOqruchq5q57brhPLOLptSouuyaEBhBX44lukuHyPNKcJpnOW-oFPm6u8x62iyJpSBWBv-3JPZk_dorDGX3dN1a8=s550",
    );
    const result = parseBloggerXml(logoXml);
    expect("error" in result).toBe(false);
    if ("error" in result) return;
    const header = result.doc.sections[0]!.widgets.find((w) => w.id === "Header1")!;
    expect(header.settings.imageUrl).toBe("/assets/images/azura-nook-header.png");
    expect(
      result.report.warnings.filter((w) => w.includes("cannot download it")),
    ).toHaveLength(1);
    const exported = exportBloggerXml(result.doc, result.report.name);
    expect(exported.xml).toContain(
      "https://blogger.googleusercontent.com/img/a/AVvXsEgaIyjvVs1pxsDIR7Eo0f__pypBFrBND8a1WJBGJ0G5sL0p6HKLOoqymvw70_TueNIsA5oqUtW37sf-Y-JxFTV1o9NzoZcSUOzBjY7HOqruchq5q57brhPLOLptSouuyaEBhBX44lukuHyPNKcJpnOW-oFPm6u8x62iyJpSBWBv-3JPZk_dorDGX3dN1a8=s550",
    );
    expect(exported.xml).not.toContain("/assets/images/azura-nook-header.png");
  });

  it("round-trips the header, image and link list back to Blogger names", () => {
    const parsed = parseBloggerXml(AZURANOOK_SHAPED);
    expect("error" in parsed).toBe(false);
    if ("error" in parsed) return;
    const exported = exportBloggerXml(parsed.doc, parsed.report.name);
    expect(exported.xml).toContain('name="displayUrl"');
    expect(exported.xml).toContain('name="displayWidth"');
    expect(exported.xml).toContain('name="displayHeight"');
    expect(exported.xml).toContain('name="timestampLabel"');
    expect(exported.xml).toContain('name="text-0">Home');
    expect(exported.xml).toContain('name="link-0">https://example.com/');
    expect(exported.xml).toContain('name="text-1">About');
    expect(exported.xml).toContain('name="link-1">https://example.com/about');
    expect(exported.xml).toContain('name="link">https://example.com/</');
    const again = parseBloggerXml(exported.xml);
    expect("error" in again).toBe(false);
    if ("error" in again) return;
    const links = again.doc.sections[0]!.widgets.find((w) => w.id === "LinkList1")!;
    expect(links.settings.links).toBe(
      "Home, https://example.com/\nAbout, https://example.com/about",
    );
  });
});

describe("exportBloggerXml", () => {
  it("round-trips the minimal template: same widgets, same types", () => {
    const parsed = parseBloggerXml(MINIMAL);
    expect("error" in parsed).toBe(false);
    if ("error" in parsed) return;
    const exported = exportBloggerXml(parsed.doc, parsed.report.name, parsed.report.variables);
    expect(exported.passthroughWidgets).toEqual(["Translate1"]);
    expect(exported.lossyWidgets).toEqual([]);
    const again = parseBloggerXml(exported.xml);
    expect("error" in again).toBe(false);
    if ("error" in again) return;
    expect(again.report.widgetsTotal).toBe(4);
    expect(again.report.passthrough).toBe(1);
    expect(again.report.variables[0]!.value).toBe("#0F766E");
  });

  it("exports Wordless-native widgets as HTML gadgets and says so", () => {
    const parsed = parseBloggerXml(MINIMAL);
    expect("error" in parsed).toBe(false);
    if ("error" in parsed) return;
    parsed.doc.sections
      .find((s) => s.id === "sidebar")!
      .widgets.push({ id: "Text1", kind: "text", title: "Note", settings: { content: "Hi" } });
    const exported = exportBloggerXml(parsed.doc, "Minimal Blog");
    expect(exported.lossyWidgets).toEqual(["Text1"]);
    expect(exported.xml).toContain("Wordless widget");
  });
});
