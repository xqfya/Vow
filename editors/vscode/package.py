"""Packs this folder into vow.vsix: python editors/vscode/package.py"""
import json, os, zipfile
from xml.sax.saxutils import escape

here = os.path.dirname(os.path.abspath(__file__))
p = json.load(open(here + "/package.json", encoding="utf-8"))
files = ["package.json", "README.md", "extension.js", "client.js", "language-configuration.json", "syntaxes/vow.tmLanguage.json", "snippets/vow.json", "images/vow.png", "images/vow-file.png"]
types = {"json": "application/json", "js": "application/javascript", "md": "text/markdown", "png": "image/png", "py": "text/x-python", "vsixmanifest": "text/xml"}
manifest = f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="{p["name"]}" Version="{p["version"]}" Publisher="{p["publisher"]}"/>
    <DisplayName>{escape(p["displayName"])}</DisplayName>
    <Description xml:space="preserve">{escape(p["description"])}</Description>
    <Categories>{",".join(p["categories"])}</Categories>
    <Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="{p["engines"]["vscode"]}"/></Properties>
    <Icon>extension/images/vow.png</Icon>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/>
    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/images/vow.png" Addressable="true"/>
  </Assets>
</PackageManifest>
"""
content = '<?xml version="1.0" encoding="utf-8"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">' + "".join(f'<Default Extension=".{k}" ContentType="{v}"/>' for k, v in types.items()) + "</Types>"
with zipfile.ZipFile(here + "/vow.vsix", "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("extension.vsixmanifest", manifest)
    z.writestr("[Content_Types].xml", content)
    for f in files: z.write(f"{here}/{f}", "extension/" + f)
    # How the debugger shows values; `vow debug` uses the same file.
    z.write(here + "/../../src/debug.py", "extension/debug.py")
print("wrote", here + "/vow.vsix")
