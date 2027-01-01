# Adobe After Effects ExtendScript Reference

Load this file only when scripting compositions, expressions, keyframes, or headless renders (`aerender`) in Adobe After Effects.

## ExtendScript (ES3) Language Constraints

1. **ES3 Runtime Only**: After Effects `.jsx` ExtendScript uses an ES3 engine (NOT modern ES6+). Never use `let`, `const`, arrow functions `=>`, template literals, destructuring, or `Array.prototype.map`/`forEach` inside `.jsx` scripts; use `var`, `function`, and explicit `for` loops.
2. **Always Wrap Edits in an Undo Group**:
   ```javascript
   app.beginUndoGroup("Automated Comp Update");
   try {
     // mutations here
   } finally {
     app.endUndoGroup();
   }
   ```
3. **Project Copy First**: Duplicate the `.aep` file before running destructive layer/expression batch edits.
4. **Expression Engine Check**: Confirm whether the project uses the modern **JavaScript** expression engine vs. **Legacy ExtendScript** (`app.project.expressionEngine`) before writing expression strings.
5. **Headless Rendering (`aerender`)**:
   - Probe exact `aerender` binary path for the installed AE version.
   - Pass explicit `-project`, `-comp`, `-output`, `-RStemplate`, and `-OMtemplate`, inspect exit code and rendered output with `ffprobe`, and never assume default output modules produce web-safe `yuv420p` H.264 (render ProRes/lossless intermediate and encode H.264 via FFmpeg if needed).
