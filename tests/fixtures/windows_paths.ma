//Maya ASCII 2026 scene
//Name: windows_paths.ma
//Codeset: 65001
// Hand-written fixture for msc tests (docs/testing.md).
// Paths of a project on another Windows computer, in upper and lower case that
// differ from the files next to this scene (ADR 0028):
// - reference_prop.ma as an absolute path with "\"
// - textures/checker.png as an absolute path with "/" (and Maya's "//" after
//   the project) and as a relative path with "\"
// Two quads on the XZ plane, each with a lambert that reads one file node.
file -rdi 1 -ns "prop" -rfn "propRN" -op "v=0;" -typ "mayaAscii" "C:\\msc_other_pc\\Scenes\\Reference_Prop.ma";
file -r -ns "prop" -dr 1 -rfn "propRN" -op "v=0;" -typ "mayaAscii" "C:\\msc_other_pc\\Scenes\\Reference_Prop.ma";
requires maya "2026";
currentUnit -l centimeter -a degree -t film;
createNode transform -s -n "top";
	setAttr ".v" no;
	setAttr ".t" -type "double3" 0 1000.1 0 ;
	setAttr ".r" -type "double3" -90 0 0 ;
createNode camera -s -n "topShape" -p "top";
	setAttr ".o" yes;
createNode transform -n "absolute";
createNode mesh -n "absoluteShape" -p "absolute";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 4 ".uvst[0].uvsp[0:3]" -type "float2" 0 0 1 0 1 1 0 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 4 ".vt[0:3]"  0 0 0 1 0 0 1 0 -1 0 0 -1;
	setAttr -s 4 ".ed[0:3]"  0 1 0 1 2 0 2 3 0 3 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 4 0 1 2 3
		mu 0 4 0 1 2 3;
createNode transform -n "relative";
	setAttr ".t" -type "double3" 2 0 0 ;
createNode mesh -n "relativeShape" -p "relative";
	setAttr ".uvst[0].uvsn" -type "string" "map1";
	setAttr -s 4 ".uvst[0].uvsp[0:3]" -type "float2" 0 0 1 0 1 1 0 1;
	setAttr ".cuvs" -type "string" "map1";
	setAttr -s 4 ".vt[0:3]"  0 0 0 1 0 0 1 0 -1 0 0 -1;
	setAttr -s 4 ".ed[0:3]"  0 1 0 1 2 0 2 3 0 3 0 0;
	setAttr ".fc[0]" -type "polyFaces" 
		f 4 0 1 2 3
		mu 0 4 0 1 2 3;
createNode file -n "absoluteFile";
	setAttr ".ftn" -type "string" "C:/msc_other_pc//Textures/Checker.PNG";
createNode lambert -n "absoluteMat";
createNode shadingEngine -n "absoluteSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
createNode file -n "relativeFile";
	setAttr ".ftn" -type "string" "TEXTURES\\checker.png";
createNode lambert -n "relativeMat";
createNode shadingEngine -n "relativeSG";
	setAttr ".ihi" 0;
	setAttr ".ro" yes;
select -ne :time1;
	setAttr ".o" 1;
	setAttr ".unw" 1;
connectAttr "absoluteFile.oc" "absoluteMat.c";
connectAttr "absoluteMat.oc" "absoluteSG.ss";
connectAttr "absoluteShape.iog" "absoluteSG.dsm" -na;
connectAttr "relativeFile.oc" "relativeMat.c";
connectAttr "relativeMat.oc" "relativeSG.ss";
connectAttr "relativeShape.iog" "relativeSG.dsm" -na;
// End of windows_paths.ma
