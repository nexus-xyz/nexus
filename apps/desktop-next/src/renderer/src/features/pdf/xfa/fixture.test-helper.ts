// Generated here so tests need no third-party forms.
export function form(caption: string, hybrid = false, rich = false) {
  const value = rich
    ? `<exData contentType="text/html"><body xmlns="http://www.w3.org/1999/xhtml"><p><b>${caption}</b></p></body></exData>`
    : `<text>${caption}</text>`
  const xml = `<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/">
<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/">
<subform name="form" layout="tb">
<pageSet><pageArea name="page"><contentArea x="0pt" y="0pt" w="400pt" h="600pt"/><medium short="400pt" long="600pt"/></pageArea></pageSet>
<subform name="body" w="400pt" h="100pt">
<field name="answer" w="300pt" h="30pt"><ui><textEdit/></ui><caption reserve="120pt"><value>${value}</value></caption></field>
</subform></subform></template></xdp:xdp>`
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R /NeedsRendering true /AcroForm 4 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 600] /Resources << >> >>',
    `<< /Fields [${hybrid ? '6 0 R' : ''}] /XFA 5 0 R >>`,
    `<< /Length ${xml.length} >>\nstream\n${xml}\nendstream`,
    '<< /Type /Annot /Subtype /Widget /FT /Tx /T (answer) /Rect [0 0 80 20] >>',
  ]
  let pdf = '%PDF-1.7\n'
  let table = `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`
  objects.forEach((body, i) => {
    table += `${String(pdf.length).padStart(10, '0')} 00000 n \n`
    pdf += `${i + 1} 0 obj\n${body}\nendobj\n`
  })
  return new TextEncoder().encode(`${pdf}${table}trailer\n<< /Root 1 0 R /Size ${objects.length + 1} >>\nstartxref\n${pdf.length}\n%%EOF`)
}
