//! Properties of a file in the form of XMP.

use super::File;

/// The forms that a property can have: one value, a list with and without an
/// order, a text in two languages, an attribute, a group of values, a name that
/// is there twice, an empty value and a name of nobody.
pub const PROPERTIES: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" pdf:Producer="Hollow Pine Printer" pdf:Trapped="False">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">The green boat</rdf:li><rdf:li xml:lang="de">Das grüne Boot</rdf:li></rdf:Alt></dc:title>
<dc:creator><rdf:Seq><rdf:li>Ada Brennan</rdf:li><rdf:li>Tom Marlow</rdf:li></rdf:Seq></dc:creator>
<dc:subject><rdf:Bag><rdf:li>boat</rdf:li><rdf:li>paint &amp; oars</rdf:li></rdf:Bag></dc:subject>
<dc:format>application/pdf</dc:format>
<dc:source></dc:source>
<dc:rights/>
</rdf:Description>
<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:xmpMM="http://ns.adobe.com/xap/1.0/mm/" xmlns:stRef="http://ns.adobe.com/xap/1.0/sType/ResourceRef#" xmlns:pine="http://hollow-pine.example/terms/">
<xmp:CreateDate>2019-03-17T10:20:30+01:00</xmp:CreateDate>
<xmp:CreatorTool>  Writer
 of letters  </xmp:CreatorTool>
<xmpMM:DerivedFrom rdf:parseType="Resource"><stRef:documentID>uuid:1</stRef:documentID></xmpMM:DerivedFrom>
<pine:shelf>14</pine:shelf>
<pine:shelf>15</pine:shelf>
<pine:page rdf:resource="http://hollow-pine.example/boat"/>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

/// The end is missing, and one name has no address.
pub const BROKEN_PROPERTIES: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:format>application/pdf</dc:format>
<nobody:knows>this</nobody:knows>"#;

impl File {
    /// Adds the properties of the file, as the text of an XMP packet.
    pub fn add_properties(&mut self, packet: &str) {
        let metadata = self.id();
        self.pdf.metadata(metadata, packet.as_bytes());
        self.entries.push((b"Metadata", metadata));
    }
}
