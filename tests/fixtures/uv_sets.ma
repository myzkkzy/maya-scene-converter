//Maya ASCII 2026 scene
//Name: uv_sets.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// The default "top" camera is placed as Maya saves it with Y up (ADR 0017).
// One quad on the XZ plane facing +Y with two UV sets: "map1" and "lightmap" (4 UVs each).
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
fileInfo "application" "maya";
fileInfo "product" "Maya 2026";
fileInfo "version" "2026";
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "pQuad";
createNode mesh -n "pQuadShape" -p "pQuad";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 4 ".uvst[0].uvsp[0:3]" -type "float2" 0 0 1 0 1 1 0 1;
	setAttr ".uvst[1].uvsn" -type "string" "lightmap";
	setAttr -s 4 ".uvst[1].uvsp[0:3]" -type "float2" 0.25 0.25 0.75 0.25 0.75 0.75
		 0.25 0.75;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 4 ".vt[0:3]"  0 0 0 1 0 0 1 0 -1 0 0 -1;
	setAttr -s 4 ".ed[0:3]"  0 1 0 1 2 0 2 3 0 3 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 4 0 1 2 3
		mu 0 4 0 1 2 3
		mu 1 4 0 1 2 3;
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
// End of uv_sets.ma
