import os,sys,tempfile,unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
if __name__=='__main__':
    with tempfile.TemporaryDirectory(prefix='cstimer-tests-') as temp:
        os.environ['APPDATA']=temp
        os.environ['QT_QPA_PLATFORM']='offscreen'
        os.environ['QT_QPA_FONTDIR']='C:/Windows/Fonts'
        os.environ['CSTIMERPRO_LANGUAGE']='en'
        sys.path.insert(0,'tests')
        suite=unittest.defaultTestLoader.discover('tests')
        with open('tools/_test_results.log','w',encoding='utf-8') as log:
            result=unittest.TextTestRunner(stream=log,verbosity=2).run(suite)
        print(f'Tests {result.testsRun}, failures {len(result.failures)}, errors {len(result.errors)}',flush=True)
        raise SystemExit(not result.wasSuccessful())
