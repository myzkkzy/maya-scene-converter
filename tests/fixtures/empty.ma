//Maya ASCII 2026 scene
//Name: empty.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md): a scene with no DAG nodes.
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
fileInfo "application" "maya";
fileInfo "product" "Maya 2026";
fileInfo "version" "2026";
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
// End of empty.ma
