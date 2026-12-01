<?xml version="1.0" encoding="UTF-8"?>
<!-- Publishes any part of the sample Field Guide (cover, front matter or a
     task) as HTML with print CSS: open it in a browser, or make a PDF with
     an HTML-to-PDF program such as WeasyPrint (File > Publication PDF).

     There is no XSL-FO step: the page and its print layout are plain HTML
     and CSS. A few templates use patterns that get slow on big
     publications, for Find slow spots and Suggest improvements to show. -->
<xsl:stylesheet version="2.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:output method="html" indent="yes"/>
  <xsl:param name="status" select="'final'"/>

  <xsl:template match="/module">
    <html>
      <head>
        <title><xsl:value-of select="(title, cover/title)[1]"/></title>
        <style>
          @page { size: A4; margin: 20mm 18mm; @bottom-center { content: counter(page); } }
          body { font-family: "Segoe UI", Arial, sans-serif; font-size: 10.5pt; line-height: 1.45; color: #1d2024; }
          h1 { color: #24534a; font-size: 20pt; margin: 0 0 8pt; }
          .cover { text-align: center; padding-top: 70mm; page-break-after: always; }
          .cover h1 { font-size: 30pt; }
          .cover .subtitle { font-size: 15pt; color: #555; }
          .cover .edition { margin-top: 40mm; color: #777; }
          .warning { border-left: 4px solid #b03a2e; background: #fdecea; padding: 6pt 9pt; margin: 8pt 0; break-inside: avoid; }
          .warning strong { color: #b03a2e; }
          ol.procedure { margin: 6pt 0 6pt 18pt; }
          figure { text-align: center; break-inside: avoid; }
          figcaption { font-style: italic; }
          .draft { color: #b03a2e; font-weight: bold; }
        </style>
      </head>
      <body>
        <xsl:if test="$status = 'draft'"><p class="draft">DRAFT</p></xsl:if>
        <xsl:apply-templates/>
      </body>
    </html>
  </xsl:template>

  <xsl:template match="cover">
    <div class="cover">
      <h1><xsl:apply-templates select="title"/></h1>
      <p class="subtitle"><xsl:apply-templates select="subtitle"/></p>
      <p class="edition">Edition <xsl:value-of select="edition"/>, <xsl:value-of select="date"/></p>
    </div>
  </xsl:template>

  <xsl:template match="module/title"><h1><xsl:apply-templates/></h1></xsl:template>
  <xsl:template match="para"><p><xsl:apply-templates/></p></xsl:template>
  <xsl:template match="b"><strong><xsl:apply-templates/></strong></xsl:template>
  <xsl:template match="i"><em><xsl:apply-templates/></em></xsl:template>

  <xsl:template match="safetySummary">
    <h2>Safety summary</h2>
    <xsl:apply-templates/>
  </xsl:template>

  <xsl:template match="warning">
    <div class="warning"><strong>WARNING </strong><xsl:apply-templates/></div>
  </xsl:template>

  <xsl:template match="procedure">
    <ol class="procedure"><xsl:apply-templates/></ol>
  </xsl:template>

  <!-- Numbers every step from the start of the document. -->
  <xsl:template match="step">
    <li id="{@id}" value="{count(preceding::step) + 1}"><xsl:apply-templates/></li>
  </xsl:template>

  <!-- Figures are numbered through the whole document. -->
  <xsl:template match="figure">
    <figure id="{@id}">
      <img src="{graphic/@href}" alt=""/>
      <figcaption>Figure <xsl:number level="any" count="figure"/>. <xsl:apply-templates select="title/node()"/></figcaption>
    </figure>
  </xsl:template>

  <!-- A link shows the title of what it points to, found by searching
       the whole document. -->
  <xsl:template match="xref">
    <a href="#{@linkend}">
      <xsl:choose>
        <xsl:when test="//*[@id = current()/@linkend]/title">
          <xsl:value-of select="//*[@id = current()/@linkend]/title"/>
        </xsl:when>
        <xsl:otherwise><xsl:apply-templates/></xsl:otherwise>
      </xsl:choose>
    </a>
  </xsl:template>
</xsl:stylesheet>
